# La historia de Quark Notes

Volver al [README](../README.es.md)

Cómo se hizo la app, paso a paso: el problema de cada etapa, los caminos que había, qué se
eligió y por qué. Las fuentes son el [CHANGELOG](../CHANGELOG.es.md), el
[plan de madurez](PLANO-DE-MATURIDADE.md) y el [modelo de amenazas](MODELO-DE-AMEACAS.md)
(los dos en portugués). Cuando el motivo de una decisión no se escribió en su momento, aquí
aparece solo la decisión.

## Índice

- [Cómo se repartió el trabajo](#cómo-se-repartió-el-trabajo)
- [1. Los cimientos](#1-los-cimientos)
- [2. El plan](#2-el-plan)
- [3. La IA que se queda en casa](#3-la-ia-que-se-queda-en-casa)
- [4. La biblioteca científica](#4-la-biblioteca-científica)
- [5. La auditoría del cifrado](#5-la-auditoría-del-cifrado)
- [6. La defensa contra archivos](#6-la-defensa-contra-archivos)
- [7. El día a día y los tipos de nota](#7-el-día-a-día-y-los-tipos-de-nota)
- [8. De la referencia a la tesis](#8-de-la-referencia-a-la-tesis)
- [9. Enlaces, grafo y sitio](#9-enlaces-grafo-y-sitio)
- [10. Modelos nuevos, reuniones y conformidad](#10-modelos-nuevos-reuniones-y-conformidad)
- [11. La app en manos de quien la usa](#11-la-app-en-manos-de-quien-la-usa)
- [Qué enseñaron los errores](#qué-enseñaron-los-errores)
- [Qué queda abierto](#qué-queda-abierto)

## Cómo se repartió el trabajo

Una persona mantiene el proyecto y trabaja con una IA, Claude Code. Es la relación entre el
dueño de una obra y el maestro: uno sabe para qué sirve la casa, el otro sabe levantar la
pared, y ninguna pared se da por terminada sin la plomada.

| Quién | Qué hace | Ejemplos registrados |
|---|---|---|
| **La persona** | Define qué entra y en qué orden, elige entre caminos, aprueba dependencias, autoriza las fusiones y publica | Pidió la defensa contra archivos y las fases académicas (02/12) y la de reuniones y conformidad (14/12); dejó fuera MedGemma por su licencia; puso en pausa el servidor en la VPS (24/12) |
| **La IA** | Investiga, escribe planes, código, pruebas y documentos, y audita su propio trabajo | El modelo de amenazas enumeró trece hallazgos en código que ya existía |
| **Las máquinas** | Repiten las comprobaciones sin cansarse | La compuerta, pruebas en Postgres y pgrust, modelos de verdad, tres escáneres, fuzzing |
| **Un revisor automático** | Lee cada cambio con otros ojos | CodeRabbit comentó los pull requests; el CHANGELOG cuenta los hallazgos y qué se hizo con ellos |

Cuatro reglas valieron de principio a fin:

1. **Cada corrección tiene una prueba que falla sin ella.** En varias revisiones, la corrección se deshizo a propósito para ver fallar la prueba.
2. **Nada entra sin pasar por la compuerta** (`scripts/check.sh`), y una prueba no se apaga para que pase.
3. **Dependencia nueva solo con aprobación**, con la licencia revisada y, por regla general, más de dos semanas publicada, para que una versión adulterada tenga tiempo de descubrirse.
4. **Cada versión abre en lenguaje sencillo**: qué cambió para quien la usa, antes de los nombres de archivos.

## 1. Los cimientos

*30/11/2026 · v0.1 a v0.2.7*

La v0.1 ya traía la bóveda cifrada, el motor de documentos, la pizarra infinita y la
sincronización en la que el servidor no lee nada.

- **El motor en un proceso separado.** Quarkdown reescrito en Rust está bajo la GPL, y la app es propietaria. El motor pasó a ser un programa aparte que conversa por mensajes, como un editor que llama a `git` sin volverse GPL.
- **La v0.1 terminó con una lista honesta de lo que faltaba**, y la v0.2 resolvió casi toda. El punto principal: quien era quitado de una nota seguía leyendo lo que venía después. Desde entonces, quitar a alguien cambia la llave de la nota.
- **Lo que se descartó:** el protocolo OPAQUE, para entrar con contraseña. Los dispositivos ya entran con una identidad propia y ninguna contraseña llega al servidor, así que no tendría función.
- **Atacar la propia app desde temprano.** La v0.2.4 trajo 32 pruebas de ataque, y los escáneres empezaron a correr en cada pull request. El primer escaneo completo y la revisión automática encontraron seis puntos (v0.2.5). Uno de ellos: detrás de un proxy, el servidor leía un campo de dirección que el propio cliente podía escribir, y así se podían esquivar los límites de inicio de sesión.

## 2. El plan

*30/11/2026 · v0.2.8*

Había mucho por hacer y ningún orden. El [plan de madurez](PLANO-DE-MATURIDADE.md) dividió el
camino en fases con una condición: si el trabajo se detuviera en cualquiera de ellas, la app
ya sería mejor que antes. Empezó con nueve fases y hoy tiene 21, de la 0 a la 20. Las nuevas
entraron por el camino, cada una con objetivo, entregas, riesgos y un "listo cuando".

## 3. La IA que se queda en casa

*30/11 a 02/12/2026 · v0.3.0 a v0.8.0*

| Problema | Caminos | Elección y motivo |
|---|---|---|
| Encontrar una nota por su significado | ONNX con una extensión en C en la base de datos, o un modelo en Rust puro con una tabla común | Rust puro (candle). El proyecto prohíbe el código `unsafe` y las extensiones en C, y comparar los vectores uno a uno tarda pocos milisegundos en una bóveda personal |
| Responder preguntas sin inventar | Un agente que decide qué leer, o un orden fijo | Orden fijo: buscar primero, responder después, con citas. Es fácil de comprobar y sirve a modelos pequeños |
| Ejecutar el modelo sin abrir un puerto | Un puerto de red local, o un canal privado del sistema | `llama-server` en un proceso aparte, por un socket en una carpeta privada |
| Recordar entre conversaciones | Una biblioteca de memoria, o la propia bóveda | La bóveda, que ya guarda, cifra y sincroniza. Otra biblioteca traería más archivos que proteger |
| Dejar que el modelo toque la pizarra | Darle acceso directo, o solo propuestas | El modelo escribe un pedido, el núcleo comprueba cada línea y todo entra junto: un Ctrl+Z lo deshace |
| Usar un modelo de la nube | Una biblioteca ya hecha, con cerca de 25 paquetes nuevos, o HTTP directo | HTTP directo, con el cliente que ya descargaba los modelos. Solo con la llave de la persona, y apagado al principio |

En el mismo período, la interfaz cambió MUI por Material Web (v0.4.1 y v0.4.2), la biblioteca
oficial de Material 3. El riesgo quedó escrito: está en mantenimiento, a la espera de nuevos
responsables. Si se detiene, el plan es copiar al proyecto los componentes que la app usa.

## 4. La biblioteca científica

*02/12/2026 · v0.9.0 a v0.9.17*

Los artículos ganaron ficha, portada, resumen estructurado y una carpeta con tabla. La regla
fue mostrar de dónde viene cada dato e ir a internet solo con permiso, porque un metadato
equivocado engaña más que uno ausente. También fue cuando el README pasó a ser una vitrina y
las notas de cada versión se mudaron al CHANGELOG (v0.9.17).

## 5. La auditoría del cifrado

*03 a 06/12/2026 · v0.9.18 a v0.9.57*

Cada fase anterior había abierto un camino nuevo por el que un dato podría salir del
dispositivo. La auditoría empezó por un documento, y no por código: el
[modelo de amenazas](MODELO-DE-AMEACAS.md) (en portugués), con quién podría atacar, qué ve
cada uno y trece hallazgos.

- **El lector que podía escribir.** Lector y editor recibían la misma llave, y solo el servidor impedía que el lector escribiera. Ahora cada edición la firma quien la escribió (v0.9.24).
- **Un borrado que no borraba.** "Borrar para siempre" dejaba copias cifradas en el servidor. Pasó a borrarlas también allí (v0.9.45).
- **Cambiar las llaves de la cuenta.** Si la llave maestra se filtrara, cambiar la contraseña no serviría. El cambio completo, con 24 palabras nuevas, llegó en seis etapas (v0.9.25 a v0.9.30).
- **Prepararse para la computadora cuántica.** Un sobre copiado hoy podría abrirse en el futuro. Las invitaciones y las firmas pasaron a combinar el método actual con uno poscuántico (v0.9.48 a v0.9.55). La persona eligió la opción más firme, cambiar en el momento, y pidió cerrar también la rendija que quedaba (v0.9.56).
- **Pruebas que atacan solas.** Miles de entradas dañadas (v0.9.42) y un fuzzer que aprende de cada intento (v0.9.44). Las primeras encontraron un punto real en un cambio de llave.
- **Vigilar la calidad.** En la v0.9.31 había 5.696 líneas repetidas y 1.040 funciones sin comentario. Se volvió regla que esos números solo pueden bajar, y que el código nuevo no aumenta ninguno de los dos.

## 6. La defensa contra archivos

*06 y 07/12/2026 · v0.9.58 a v0.9.67*

Un servidor que no lee el contenido tampoco puede buscar virus en él. La respuesta fue una
regla: **el servidor nunca interpreta un archivo**, solo guarda y reenvía. La inspección
ocurre en el dispositivo, donde los PDF los lee un proceso separado, encerrado por el sistema
en Linux. También entraron cuotas, limpieza de archivos huérfanos, consulta opcional al
antivirus de la computadora y una [guía de incidentes](ROTEIRO-DE-INCIDENTE.md) (en portugués).

## 7. El día a día y los tipos de nota

*07 a 11/12/2026 · v0.9.68 a v0.9.81*

- **Sala limpia.** La inspiración del planificador, OpenTodo, es AGPL: copiar un fragmento obligaría a abrir la app entera bajo la misma licencia. Por eso vino primero una [especificación propia](PLANEJADOR.md) (en portugués), y el código se escribió a partir de ella, sin el original abierto al lado.
- **Cada nota en su forma.** Tabla, mapa mental, panel, código y Mermaid. Se guarda celda por celda, idea por idea o bloque por bloque, para que dos dispositivos trabajen en partes distintas a la vez sin que uno borre el trabajo del otro. Si los dos cambian la misma celda, queda uno de los valores.
- **El vidrio.** La persona pidió evaluar la biblioteca glisse, de efecto de vidrio. Trae componentes con estilo propio, que chocarían con los de Material Web, así que el efecto se hizo con el CSS que la app ya tenía, solo en las superficies flotantes (v0.9.81).

## 8. De la referencia a la tesis

*11 a 14/12/2026 · v0.9.80 a v0.9.98*

| Problema | Elección y motivo |
|---|---|
| El estilo ABNT disponible describe la norma de 2002 | Estilo propio sobre `hayagriva`, comprobado con los ejemplos de las normas vigentes |
| Leer PDF dentro de la app | PDF.js, cargado solo cuando se abre el primer PDF |
| Cuándo repasar cada resaltado | FSRS, que calcula el plazo y, con suficientes respuestas, se ajusta a la memoria de la persona |
| Paginar la tesis en el formato de la norma | Typst para el PDF, porque el motor Quarkdown no pagina en ese formato; el DOCX lo escribe la propia app |
| Que dos revisores decidan sin influirse | Cribado a ciegas, con la concordancia medida por el kappa de Cohen |

Cada biblioteca nueva se aprobó antes de entrar: `hayagriva` el 11/12, PDF.js el 12/12, FSRS
y Typst el 13/12.

## 9. Enlaces, grafo y sitio

*14 y 15/12/2026 · v0.9.99 a v0.10.5*

- **El enlace guarda solo el código de la nota.** Renombrar no rompe nada, y compartir una nota no cuenta los títulos de las otras.
- **Publicar empezó por una evaluación escrita.** Comparó tres caminos ([el documento](PUBLICACAO-NA-WEB.md), en portugués). Ganó exportar un sitio, que es gratis y no depende de un servidor. Publicar por enlace quedó para una versión de pago en la nube, después de una revisión jurídica.

## 10. Modelos nuevos, reuniones y conformidad

*15 a 22/12/2026 · v0.10.6 a v0.10.31*

- **La medición eligió el modelo.** 50 preguntas sin red, en la misma máquina de 4 núcleos y 16 GB:

  | Modelo | Aciertos | Tiempo medio |
  |---|---|---|
  | Gemma 4 E4B | 50 de 50 | 16,0 s |
  | Qwen3-4B | 49 de 50 | 19,5 s |
  | Gemma 4 E2B | 50 de 50 | 6,0 s |

  El E4B pasó a ser el modelo por defecto para 16 GB, y el E2B, la sugerencia para 8 GB. "Acierto" aquí es citar la nota correcta o decir que la respuesta no está en las notas; el texto de la respuesta no se corrigió.
- **Dictado desde cualquier lugar.** En otra app, el texto va al portapapeles, en vez de que Quark Notes simule el teclado.
- **Reuniones.** Las ideas vienen de Meetily y OpenWhispr, sin usar el código. El sonido puede borrarse en el plazo elegido.
- **Conformidad sin sello.** Notas sensibles, diario de acceso, exportar todo y borrar la cuenta están vinculados a las normas en [Conformidad](CONFORMIDADE.md) (en portugués). Esto no es una certificación, que depende de un auditor externo.

## 11. La app en manos de quien la usa

*22 a 26/12/2026 · v0.10.32 a v0.11.7*

- **Usarla de verdad.** Al abrir la app instalada, Mermaid falló, aunque pasaba en las pruebas (v0.10.32). Una prueba de extremo a extremo trajo después una lista de correcciones (v0.10.34).
- **Sin VPS, por ahora.** El 24/12 la persona decidió que la app corre solo en la computadora de cada persona. El servidor sigue en el repositorio, para quien quiera ejecutar el suyo.
- **Una cara propia.** La marca y la apertura, con un agujero negro, un libro de magia y seis símbolos (v0.10.35).
- **Instaladores y actualización firmada (v0.11.0).** Quien controla la llave de firma controla lo que entra en la computadora de todos. Por eso el trabajo se repartió en tres: el que compila no ve la llave, el que firma no compila y el que publica no tiene la llave. Publicar es el clic de una persona.
- **Lo que devolvió el uso (v0.11.1).** El cribado no mostraba el resumen en la etapa "Título y resumen", la fecha valía solo en un formato y la tarjeta de repaso daba la respuesta junto con la pregunta. Los tres se corrigieron.
- **La llave pública entró en la app (v0.11.2).** El 25/12/2026, ninguna versión se había publicado para descargar.
- **Todo con la misma regla (v0.11.3).** La persona notó casillas, campos y botones fuera de línea. Cada pantalla tenía sus propios márgenes. Las medidas pasaron a un solo lugar, y una prueba avisa cuando una pantalla usa un estilo que no existe.
- **Los primeros minutos (v0.11.4 y v0.11.5).** La app se instaló desde cero y se usó como quien la abre por primera vez. Así, y no en las pruebas automáticas, apareció el peor defecto: la búsqueda escribía dentro de la nota abierta. Cada parte funcionaba por separado; el error vivía en el camino entre dos pantallas. La v0.11.5 cerró la segunda mitad de la lista: la app ahora dice que guardó, y pide de vuelta tres de las 24 palabras el día en que se anotan. La v0.11.6 hizo que esa pregunta sobreviva al cierre de la app a medio camino. La v0.11.7 llevó la búsqueda al lector de PDF.

## Qué enseñaron los errores

| Qué pasó | Qué enseñó |
|---|---|
| Mermaid funcionaba en las pruebas y fallaba en la app, porque la app congela el molde común de los objetos de JavaScript (v0.10.32) | Una prueba no sustituye abrir el programa instalado |
| Con 2.000 artículos, abrir la lista congelaba la ventana 15,8 s; hoy la mayor pausa al abrir es de 0,1 s (v0.10.34) | Probar con una bóveda grande, y no solo con la de ejemplo |
| Armar el índice de 10.000 notas tardaba 27 s, porque guardar una nota releía todo; el defecto apareció al preparar una prueba (v0.10.0) | Medir el costo de guardar, y no solo el de buscar |
| "1.500" se volvía 1,5 en una tabla en portugués (v0.10.34) | Los números y las fechas dependen del idioma. La app no puede adivinar lo que ya se guardó mal, y las notas de la versión piden comprobarlo |
| Los tres modelos fallaban las mismas dos preguntas (v0.10.6) | Cuando todos fallan igual, el defecto suele estar antes: era la búsqueda |
| El DOI impreso en un PDF podía ser de un artículo citado (v0.9.5) | Un dato sin origen seguro es una sugerencia, no un hecho |
| Desde la v0.3.1, algunas copias del sonido dictado solo se liberaban, sin borrarse de la memoria. La v0.10.12 pasó a borrar las de la app y dijo que las del motor de transcripción siguen solo liberadas | Decir el límite exacto de una promesa de privacidad |
| "Borrar para siempre" dejaba copias en el servidor (hallado en la v0.9.18, cerrado en la v0.9.45) | Comprobar la promesa en todos los lugares donde vive el dato |

## Qué queda abierto

- **La licencia de la app.** Hoy es propietaria y solo el motor es GPL-3.0. El 25/12/2026 se decidió que siga cerrada mientras un grupo pequeño de personas invitadas la prueba; la elección vuelve a la mesa después.
- **La primera publicación**, los certificados de pago de Microsoft y Apple y el servidor en la VPS.
- **El modelo de lenguaje en Windows** y el cierre del lector de PDF en Windows y macOS.
- **El resto de la fase 11**: vistas de carpeta, etiquetas, galería de plantillas y agentes de fuera.

La lista comentada está en [Próximos pasos](PROXIMOS-PASSOS.es.md).
