# Changelog (español)

**[Português](CHANGELOG.md) · [English](CHANGELOG.en.md) · Español · [简体中文](CHANGELOG.zh-CN.md)**

Lo que cambió en cada versión de Quark Notes, en lenguaje sencillo, de la más
nueva a la más antigua. Es la traducción de las notas de versión que antes
estaban en el README en español. El [CHANGELOG en portugués](CHANGELOG.md) es la
referencia y además trae las secciones técnicas (archivos y funciones) de cada versión.

Volver al [README](README.es.md).

## Errores y ajustes de las versiones

### v0.9.54: el servidor exige la segunda firma

- **El servidor ahora exige la segunda firma para entrar en la cuenta, quitar un dispositivo y cerrar la cuenta.** Hasta ahora, la firma poscuántica (ML-DSA-87) la comprobaban las apps, entre personas; el servidor solo miraba la clásica (Ed25519). Ahora, en cuanto el servidor recibe la tarjeta de tu cuenta con la clave ML-DSA, guarda esa clave mientras la cuenta permanezca abierta y pide las dos firmas en tres momentos: en el certificado de cada dispositivo que entra, al quitar un dispositivo de la cuenta y al cerrar la cuenta antigua tras un cambio de claves. Piensa en el portero de un edificio que, una vez registrado tu segundo documento, ya no deja pasar a quien muestra solo el primero, aunque sea una copia perfecta.
- **La clave guardada no cambia ni desaparece.** Una tarjeta que llega después sin la clave ML-DSA, o con otra, se rechaza, así que nadie puede "rebajar" tu cuenta a la firma antigua. Si tu cuenta ya había enviado la tarjeta antes de esta versión, el servidor guarda la clave en el primer inicio de sesión de una app actualizada, siempre que esa tarjeta ya traiga la clave ML-DSA (las de la v0.9.51 en adelante la traen). Una tarjeta de la v0.9.50 o anterior no la tiene: la clave solo se guarda cuando la app actualizada envía su tarjeta nueva, justo después de entrar, y hasta entonces el servidor comprueba solo la firma clásica. Mientras exista la cuenta, la clave guardada no cambia ni desaparece; solo cerrar la cuenta la borra.
- **Servidor y apps deben actualizarse juntos.** El protocolo de Sync pasa a ser el 9. Una app de la v0.9.53 o anterior no se conecta a un servidor de la v0.9.54, ni al revés.
- **Un aviso para quien cambió las claves de su bóveda en la v0.9.53 o antes y no ha sincronizado desde entonces.** La solicitud para cerrar la cuenta antigua, guardada en el dispositivo, se hizo sin la firma nueva, y la identidad antigua ya no existe para firmarla. En la mayoría de los casos aún cierra la cuenta antigua, porque el servidor solo guarda la clave ML-DSA de una cuenta cuando una app actualizada entra en ella. Pero si el servidor ya guarda la clave de esa cuenta antigua, rechaza la solicitud. Para no quedarse atascada, la app desiste de cerrar la cuenta antigua y sincroniza por la nueva. La cuenta antigua queda abierta en el servidor con lo que se guardó en ella antes del cambio, siempre cifrado. La app lo avisa en la pantalla de Sync, y el aviso se queda ahí hasta que toques "Entendido". Si otro de tus dispositivos sigue en la cuenta antigua, su pantalla de Sync ofrece "Entrar con las palabras nuevas".
- **Un límite que sigue.** El servidor guarda la clave ML-DSA la primera vez que la ve. Quien hubiera falsificado la firma clásica antes de eso podría hacer que el servidor guardara su clave. Es la misma confianza en el primer uso que las apps ya tienen con la tarjeta de cada persona.

### v0.9.53: la tarjeta de cambio de domicilio recibe la segunda firma

- **La tarjeta de cambio de domicilio también lleva ahora la segunda firma.** Cuando alguien cambia las claves de su bóveda, la app envía a sus contactos una "tarjeta de cambio de domicilio": la identidad antigua firma "mi nueva identidad es esta" y la nueva firma la misma frase. Hasta ahora, solo con la firma clásica (Ed25519). Ahora cada una también firma con la poscuántica (ML-DSA-87). Quien ya tiene la tarjeta nueva de la persona (con la clave ML-DSA) exige esa segunda firma: una tarjeta de cambio sin ella no mueve ninguna nota. Es el mismo cuidado que la v0.9.52 trajo a las invitaciones y a los cambios de clave, ahora en el documento que más vale la pena falsificar, porque es el que dice "sigue a esta persona a otro lugar".
- **La lista de quién participa en tus notas se queda con una sola firma, a propósito.** Esa lista viaja cerrada en una caja fuerte que solo tus dispositivos abren, con una clave simétrica, del tipo que las computadoras cuánticas no amenazan. Una segunda firma ahí dentro solo aumentaría el tamaño, sin proteger de nadie.
- **Un cuidado para quien cambió las claves de su bóveda en la v0.9.51 o en la v0.9.52.** La tarjeta de cambio hecha en esas dos versiones no tiene la firma nueva, y la identidad antigua ya no existe para volver a firmar. Quien ya tenía tu tarjeta nueva rechazará ese cambio. Qué hacer depende de quién es el dueño de la nota:
  - **Si eres el dueño:** para esas personas la nota se queda en la cuenta antigua. Pídeles que antes copien a otro lugar lo que hayan escrito en ella sin conexión y todavía no se haya subido, y que después borren la copia antigua definitivamente (también de la papelera). Entonces tú vuelves a compartir la nota desde tu identidad nueva, y les llega como nota nueva.
  - **Si participas en la nota de otra persona:** la app del dueño rechaza el aviso de cambio. Envía al dueño tu nuevo código para compartir: quita tu identidad antigua de la nota y la comparte de nuevo con la nueva. Nadie tiene que borrar nada, y mientras tanto sigues leyendo tu copia.
  - **Quien cambió las claves antes de la v0.9.51** solo se ve afectado si el cambio todavía no se había aceptado cuando la otra parte recibió tu tarjeta nueva (con la clave ML-DSA); los mismos pasos lo resuelven.
- **Un cambio aceptado e interrumpido a medias ya no queda colgado.** Si la respuesta a un aviso de cambio se cortó a medias y la tarjeta dejó de valer (por ejemplo, por el motivo anterior), la app deshace la parte que no empezó y termina solo lo que ya había empezado, en lugar de dejar una deuda que bloqueaba para siempre el cambio de tus propias claves.
- **Todas las invitaciones crecieron.** Con las firmas nuevas, la tarjeta de cambio de domicilio pasó de 1 KB a unos 13 KB. Para que el servidor no descubra por el tamaño qué invitación lleva un cambio (o qué rol da), la parte oculta de toda invitación ahora tiene al menos 16 KB en lugar de 1 KB, y por eso tiene el mismo tamaño en invitaciones de lector y de editor, con o sin cambio. La invitación completa todavía varía en un punto que el servidor ya veía: la invitación poscuántica es más grande que la clásica.
- **Quien entra en una nota con muchos cambios de clave la lee entera.** Con la parte oculta más grande, queda menos espacio en la invitación para las claves antiguas de una nota (en una prueba con 600 cambios, caben 122 en lugar de 195). Sin ellas, quien entra podría no leer lo que se escribió con las claves que quedaron fuera, a veces el texto entero. Ahora, cuando la invitación a alguien que todavía no participa en la nota no puede llevarlas todas, la app primero junta el historial de la nota en el servidor en una única instantánea, cerrada con la clave que la invitación entrega, y solo entonces invita: la persona lee la nota tal como está, con el historial dentro de la instantánea. Quien ya participa en la nota y ya recibió la invitación tiene las claves antiguas, así que una nueva invitación para esa persona no junta nada; si la invitación anterior aún no le llegó, la nueva junta el historial igualmente.
- **Nada cambia en tu pantalla y no hace falta actualizar todo a la vez.** El protocolo de Sync sigue en 8; una app anterior ignora las firmas nuevas y comprueba las antiguas, como siempre.

### v0.9.52: la segunda firma ahora es obligatoria

- **La segunda firma ahora se exige a quien ya actualizó.** En la v0.9.51 la app empezó a escribir una segunda firma, ML-DSA-87, en las invitaciones y los cambios de clave, pero todavía solo comprobaba la antigua. Ahora exige las dos: en una invitación, en cuanto la app conoce la clave nueva de quien la envió (por su tarjeta); en un cambio de clave de una nota, a partir del primer cambio de esa nota que el dispositivo ve con las dos firmas (ver más abajo). Es como la notaría que, tras empezar a usar un segundo sello a prueba de falsificaciones, rechaza toda escritura nueva que lleve solo el sello antiguo.
- **La tarjeta de cada persona se cambia por la completa, nunca al revés.** Las personas que ya conocías tienen guardada en tu bóveda la tarjeta de antes, sin la clave nueva. La app vuelve a pedir su tarjeta y, cuando llega la misma tarjeta con la clave nueva, guarda esa en su lugar. Un servidor que después mande la tarjeta sin la clave nueva es ignorado.
- **Lo que se firmó antes de que la persona actualizara sigue valiendo, con dos salvedades.** Los cambios de clave antiguos de una nota se siguen aceptando solo con la firma antigua. En cada dispositivo, la regla de las dos firmas empieza con el primer cambio de clave de esa nota que ve con las dos (en el dispositivo del dueño, con el primer cambio que él mismo hace después de actualizar); desde ahí, ningún cambio de esa versión en adelante pasa solo con la antigua. Un cambio de clave al que le arrancaron la firma nueva antes de que el dispositivo lo viera por primera vez parece uno de antes de la actualización y pasa solo con la antigua: es el límite honesto de esta parte.
- **Invitaciones desde un dispositivo sin actualizar.** Una invitación que alguien envió antes de actualizar, y que aún esperaba en tu bandeja, se rechaza si ya tienes su tarjeta nueva. Basta con que un dispositivo suyo actualice para que su tarjeta nueva te llegue; si la reenvía desde otro dispositivo que sigue en la v0.9.50 o anterior, la invitación sale otra vez sin la firma nueva y se rechaza de nuevo. Pídele que actualice el dispositivo desde el que envía antes de reenviarla. Con los cambios de clave pasa algo parecido, pero la regla es otra: un cambio hecho desde un dispositivo del dueño todavía antiguo es rechazado por los dispositivos que ya vieron un cambio de esa nota con las dos firmas (incluidos los del propio dueño que ya hicieron uno después de actualizar); quien aún no vio ninguno lo acepta solo con la antigua. Para evitar cambios rechazados, actualiza todos tus dispositivos antes de cambiar quién participa en tus notas.
- **Nada cambia en tu pantalla, y no hace falta actualizar todo a la vez.** El protocolo de Sync sigue siendo el 8.

### v0.9.51: una segunda firma, pensada para el futuro

- **Una segunda firma, pensada para el futuro, en las invitaciones y los cambios de clave.** Cada invitación y cada cambio de clave de una nota compartida ya iban firmados por ti (Ed25519), y esa firma es la que impide que el servidor falsifique una invitación en tu nombre. Un ordenador cuántico grande podría, algún día, imitarla. Ahora llevan también una segunda firma, ML-DSA-87, de una familia matemática que ese ordenador no rompe. Es como firmar la misma página dos veces, con dos letras distintas: quien falsifique tiene que imitar las dos. Si algún día cae la primera, la segunda delata la falsificación; si la nueva tiene un defecto aún desconocido, la antigua sigue en pie.
- **Tu tarjeta de claves lleva la nueva clave de firma.** La clave ML-DSA tiene 2592 bytes, demasiado larga para el código de compartir, así que va en la misma tarjeta que la clave poscuántica de cifrado (v0.9.48), firmada por tu identidad. Tu código de compartir y tu número de seguridad no cambian.
- **Nada cambia en tu pantalla y no hace falta actualizar todo a la vez.** El protocolo de Sync sigue siendo el 8: la firma antigua queda exactamente como era y la nueva va en un campo aparte, que una app de la v0.9.50 simplemente ignora. Por ahora la app solo escribe la segunda firma; el próximo paso hace que la exija a quien ya tiene la tarjeta nueva, y así quitar la firma nueva de una invitación deja de servir para algo.

### v0.9.50: la invitación guardada ya no muestra la nota ni el papel

- **La invitación guardada en el servidor ya no dice de qué nota es ni con qué papel.** Hasta la v0.9.49, el sobre de una invitación llevaba por fuera el id de la nota, el papel (lector o editor), la hora de la invitación, el pase de editor y, tras un cambio de claves de la cuenta, el aviso que une tu identidad antigua con la nueva. Ahora todo eso va dentro de la parte cifrada, que solo abre la persona invitada. Es como una carta cuyo asunto pasó de fuera del sobre a la primera línea, dentro. El sobre de un lector y el de un editor también tienen el mismo tamaño, así que ni el tamaño delata el papel.
- **El cambio de clave de una nota compartida tampoco dice ya de qué nota es.** Cuando quitas a alguien de una nota, la app cambia la clave y manda al servidor un aviso con la clave nueva para cada miembro. Ese aviso llevaba el id de la nota por fuera; ahora va sin él. Quien lo recibe ya sabe de qué nota es, porque llega en el historial de esa nota, y comprueba la firma con el id correcto, así que un aviso que el servidor cambie de nota no pasa.
- **Lo que el servidor sigue sabiendo, a propósito:** para aplicar la regla de quién lee y quién edita, sigue recibiendo, en una petición aparte, qué documento se compartió con qué cuenta y con qué papel. Y junto a cada sobre que espera en la bandeja de entrada hasta que la persona abre la app, el servidor anota quién lo mandó, a quién, a qué documento se refiere y cuándo llegó. Lo que cambia es lo que muestra el sobre: el id de la nota, el papel, la hora escrita por la app, el pase y la unión entre identidades ya no quedan a la vista.
- **Actualiza juntos el servidor de Sync y todos los dispositivos.** El protocolo de Sync pasa a ser el 8. Una app de la v0.9.49 no podría abrir una invitación nueva y la rechazaría sin avisar; por eso no se conecta a un servidor nuevo hasta actualizarse. Las invitaciones antiguas que ya esperaban en la bandeja siguen abriéndose.

### v0.9.49: las invitaciones nuevas salen con las dos cerraduras

- **Las invitaciones nuevas salen con las dos cerraduras.** En la v0.9.48 cada identidad recibió una clave poscuántica (ML-KEM-1024) en una tarjeta firmada. Ahora el servidor de Sync guarda esa tarjeta: tu app publica la tuya y busca la de quien invitas. Una tarjeta solo vale si su firma coincide con el código para compartir que ya tienes de esa persona, como recibir por correo la llave de un candado nuevo, comprobada con el sello que ya conoces. A partir de ahí, cada invitación nueva va cerrada con las dos cerraduras (X25519 y ML-KEM-1024), y quien copie el servidor hoy no podrá abrirla ni con un computador cuántico en el futuro.
- **La tarjeta de cada persona queda fijada en tu bóveda.** La primera tarjeta que coincide se guarda, cifrada, junto al contacto, y nunca se cambia después. Un servidor deshonesto que más tarde envíe otra tarjeta es ignorado.
- **Invitación en espera.** Si la persona aún no abrió el Quark Notes actualizado, todavía no tiene tarjeta en el servidor. En vez de enviar la invitación con una sola cerradura, la app la guarda y la muestra en la lista de quién tiene acceso: "Invitación a la espera de la tarjeta de clave de la persona; sale sola en cuanto llegue". En cuanto aparece su tarjeta (la app vuelve a mirar cada minuto mientras está conectada, y en cada nueva conexión), la invitación sale sola. Quitar a la persona o cambiar su papel mientras espera solo cambia la invitación guardada, sin cambiar la clave de la nota.
- **Actualiza juntos el servidor de Sync y todos los dispositivos.** El protocolo de Sync pasa a ser el 7. Una app antigua no se conecta a un servidor nuevo (ni al revés), así que quien se quede en la versión anterior deja de sincronizar hasta actualizar.
- **En los cambios de clave, quien ya tiene tarjeta recibe las dos cerraduras.** Cuando quitas a alguien de una nota, la clave nueva va a cada persona que se queda: con las dos cerraduras si su tarjeta está fijada, y con la cerradura clásica, como antes, si aún no abrió la app actualizada. Tu propia copia siempre va con las dos. Compartir de nuevo con quien ya está en la nota, para cambiar su papel, también vale al instante, de la misma forma: la persona ya tiene la clave, y esperar la tarjeta dejaría a un editor editando mientras no actualice.
- **Lo que falta:** el id de la nota, el papel y la hora de la invitación siguen visibles para el servidor junto al sobre; pasan a la parte cifrada en el próximo paso (8b2).

### v0.9.48: una segunda cerradura para las invitaciones, pensada para el futuro

- **Tu bóveda ganó una segunda cerradura para las invitaciones, pensada para el futuro.** Cuando compartes una nota, su clave viaja en un sobre cerrado con tu identidad (X25519). Quien copie esos sobres del servidor hoy podría intentar abrirlos dentro de muchos años con un ordenador cuántico grande. Ahora cada identidad tiene también una clave ML-KEM-1024, el estándar poscuántico del NIST, sacada de la misma clave maestra (así que tu frase de recuperación sigue bastando). El sobre nuevo se cierra con las dos cerraduras a la vez: para abrirlo hay que romper las dos, que usan matemáticas distintas. Si una falla algún día, la otra sigue resistiendo.
- **Tu código para compartir y tu número de seguridad no cambian.** La clave nueva tiene 1568 bytes, demasiado larga para pegarla en un mensaje, así que viaja en una tarjeta firmada con tu identidad. El servidor solo lleva la tarjeta y no puede cambiarla por una suya sin que falle la firma.
- **Por ahora, las invitaciones siguen con una sola cerradura.** Esta versión prepara la identidad y el formato del sobre. Las invitaciones pasan a usar las dos cerraduras cuando el servidor de Sync guarde las tarjetas (la próxima parte, que pide actualizar el servidor y todos los dispositivos juntos). Nada cambia en el uso de la app, y las invitaciones que ya tienes siguen abriéndose.
- **El plan ganó la entrega 9 de la fase 10:** limpiar también el historial de ediciones de las notas y de las conversaciones, para que un texto borrado no quede ni en las versiones antiguas.

### v0.9.47: las conversaciones con tus notas olvidan lo que borraste

- **Las conversaciones con tus notas olvidan lo que borraste.** Cuando preguntas a tus notas, la conversación guarda cada respuesta junto con el título de las notas de las que salió. Antes, borrar una nota para siempre dejaba ese título y esa respuesta en las conversaciones, como el índice de un libro que sigue citando un capítulo ya arrancado. Ahora cada respuesta sacada de esa nota pierde su texto y el título de la nota, y en su lugar aparece un aviso de que citaba una nota borrada. Tus preguntas quedan como las escribiste, y las demás notas que usó la respuesta siguen ahí para abrirlas. También vale para una nota borrada en otro de tus dispositivos, y el modelo deja de ver esas respuestas cuando sigues la conversación.
- **Un recuerdo olvidado también sale de la conversación donde lo pediste.** Cuando dices "recuerda que…", el asistente guarda el recuerdo y la conversación guarda tu pedido y la confirmación. Antes, olvidar o editar el recuerdo dejaba las palabras antiguas en ese par de mensajes. Ahora el par sale de la conversación, aquí y en tus otros dispositivos, y el resto de la conversación queda como estaba. La conversación abierta en la ventana también se actualiza cuando vuelves de la pantalla de recuerdos.
- **Usa la v0.9.47 en todos los dispositivos.** Cada dispositivo limpia sus propias conversaciones y envía la versión limpia a los demás. Un dispositivo con la versión anterior recibe esas conversaciones ya limpias, pero no limpia por sí solo una respuesta que él mismo haya dado con la nota antes de saber que se borró.
- **Lo que queda:** como con cualquier nota, el historial de ediciones de la conversación, cifrado en el dispositivo y en el servidor, aún guarda el texto antiguo. Limpiar el historial de las notas es un paso aparte.

### v0.9.46: el índice de tu cuenta ahora olvida lo que borraste

- **El índice de tu cuenta ahora olvida lo que borraste.** Quark Notes guarda un índice cifrado de todo lo que tiene la cuenta: notas, carpetas, adjuntos, portadas y con quién se compartió cada nota. Ese índice es un cuaderno donde nada se borra: para quitar una carpeta tacha la línea, pero el nombre sigue legible bajo el tachón, junto con la clave de la nota borrada y la lista de quién la recibía. Ahora, cuando algo sale del índice, el dispositivo pasa corrector sobre esas líneas en el acto: guarda que allí hubo una carpeta, pero ya no su nombre. En la misma limpieza, también olvida el valor antiguo de un campo que cambió (el nombre de una carpeta antes de renombrarla, la clave anterior de una nota). Ese valor antiguo no desaparece en el momento del cambio, sino en la limpieza siguiente: tras una eliminación, cuando el historial llega a 200 cambios o la primera vez que abres el cofre con esta versión. Un cofre que ya tenías se limpia así la primera vez que lo abres con la v0.9.46, sin esperar a la próxima vez que se borre algo.
- **El servidor de Sync también olvida.** Tras la limpieza, el dispositivo espera a que el servidor tenga todo lo que envió y manda un índice nuevo, ya limpio, para ocupar el lugar del cuaderno entero. El servidor descarta el cuaderno antiguo y pasa ese índice limpio a tus otros dispositivos, que hacen la misma limpieza. Un dispositivo que vincules a la cuenta después ya descarga el índice limpio. Si otro dispositivo tuyo escribió algo que este aún no leyó, espera: limpiar antes borraría el cambio del otro.
- **Los cambios hechos con Sync en pausa podían perderse.** Con Sync en pausa, la app a veces contaba como enviados los cambios en cola, y nunca llegaban al servidor al reactivarlo. Ahora solo lo hace una bóveda que nunca tuvo un servidor configurado; en pausa, todo queda en cola hasta que vuelva.
- **Actualiza el servidor y todos los dispositivos a la vez.** El servidor y la app pasan a hablar la versión 6 del protocolo; un dispositivo con una versión anterior de la app no se conecta a un servidor actualizado, ni al revés, hasta que ambos tengan la misma versión. Eso es lo que protege al dispositivo antiguo: no sabe leer el índice limpio y, si lo recibiera, podría no volver a abrir el cofre.
- **Lo que queda:** el índice aún guarda los códigos (ids) de notas, carpetas y personas, y los nombres de los campos, como siempre. Un índice demasiado grande para un mensaje de Sync (raro) se limpia en el dispositivo, pero no en el servidor.

### v0.9.45: borrar una nota para siempre ahora también la borra en el servidor

- **Borrar una nota para siempre ahora también la borra en el servidor de Sync.** Antes, la nota desaparecía de tus dispositivos, pero las copias cifradas de ella y de sus adjuntos seguían guardadas en el servidor, como cartas rotas en casa cuyas copias selladas siguen en la caja fuerte del banco. Ahora el dispositivo donde la borras pide al servidor que destruya el registro entero de la nota y el de cada archivo adjunto. Antes envía al servidor la lista de notas sin esa nota, para que un dispositivo tuyo que estaba sin conexión encuentre allí el borrado cuando se conecte. Si la conexión se corta a mitad, guarda el pedido y lo repite en la próxima conexión; con Sync en pausa, lo guarda hasta que lo vuelvas a activar. Si cambias de servidor antes de que salga el pedido, espera a que vuelvas al servidor antiguo: el nuevo nunca recibe un pedido que no es suyo.
- **Una nota borrada no vuelve.** Si un portátil que estaba sin conexión vuelve con ediciones de esa nota, el servidor se niega a crearla de nuevo y la nota sale también del portátil. Para eso el servidor guarda solo una lápida: el código del documento y el dueño, ambos ya seudónimos, sin nada del contenido.
- **Quien recibió la nota compartida conserva la copia que tenía, solo para lectura**, como cuando quitas a alguien de una nota, aunque su dispositivo estuviera sin conexión en ese momento. Solo el dueño borra en el servidor.
- **Actualiza el servidor y todos los dispositivos a la vez.** El servidor y la app pasan a hablar la versión 5 del protocolo; un dispositivo con una versión anterior de la app no se conecta a un servidor actualizado, ni al revés, hasta que ambos estén en la misma versión.
- **Aún falta una parte:** el historial de la lista de notas de la cuenta (el manifiesto, también cifrado) todavía guarda el nombre y la clave de la nota borrada. Eso llega en la próxima entrega.
- **Las invitaciones enviadas antes de esta versión se quedan en el servidor.** No dicen a qué nota pertenecen, así que el servidor no puede encontrarlas cuando la nota se borra. Siguen cifradas, como siempre lo estuvieron, y quien acepte una después verá que la nota ya no existe.

### v0.9.44: un fuzzer ahora revisa los datos de otras personas y del servidor

- **Un fuzzer ahora revisa los datos de otras personas y del servidor, aprendiendo de cada intento.** Las pruebas de la v0.9.42 ya probaban miles de entradas dañadas, pero a ciegas, como quien prueba mil llaves al azar. La prueba nueva es el cerrajero que acerca el oído a la cerradura: cuando una entrada hace que el código siga un camino nuevo, la guarda y varía a partir de ella, entrando cada vez más hondo. Corre sobre los mensajes del Sync, los datos cifrados, las ediciones firmadas, las invitaciones y los cambios de clave; los PDF que llegan de fuera todavía no están incluidos. Las primeras rondas probaron más de 15 millones de entradas, sin ningún fallo.
- **Corre solo en GitHub:** un minuto por lector en cada cambio y diez minutos cada lunes por la mañana. Es una herramienta de desarrollo: no va en la app ni cambia nada para quien la usa.

### v0.9.43: una pantalla muestra lo que el servidor recibe de cada nota

- **Una pantalla muestra lo que el servidor recibe de cada nota.** En el editor, el botón del ojo abre "Lo que ve el servidor de esta nota": a la izquierda, la nota como tú la ves; a la derecha, lo que el servidor de Sync recibiría por ella. Es como sostener un sobre cerrado junto a la carta que va dentro. El sobre no es un dibujo: la app firma y cifra una copia entera de la nota por el mismo camino que cada edición, muestra los bytes y los descarta; no se envía nada. Se ve lo que va en claro (la versión de la clave, un número sorteado de la pieza, el nombre del documento en el servidor, que es un código, y la cuenta, que es un seudónimo) y lo que va sellado (el texto y su firma). "Cifrar de nuevo" sella otra vez y todos los bytes cambian, con el mismo tamaño.
- **La propia pantalla revisa el sobre.** Tres comprobaciones corren sobre los bytes reales: el sobre se vuelve a abrir con la clave de la nota, no se abre con otra clave y ninguna palabra de la nota aparece en claro en lo que iría al servidor. Si alguna falla, la pantalla muestra la alarma.
- **La pantalla avisa cuando la IA en la nube está encendida.** En ese caso, las tareas de IA (preguntar, resumir, traducir) envían el texto a Anthropic protegido solo por TLS, como cualquier sitio seguro, y no por este sobre. La pantalla lo dice con todas las letras y que se apaga en Pregunta a tus notas. Con Sync apagado, avisa que nada sale del dispositivo.

### v0.9.42: miles de entradas dañadas contra todo lo que llega de fuera, y control de las bibliotecas

- **Las pruebas ahora intentan miles de entradas dañadas en todo lo que llega de fuera.** Antes, las pruebas de ataque probaban trucos conocidos uno a uno. Ahora todo lo que la app abre desde el servidor, el disco u otra persona (ediciones, la lista de notas, PDF, invitaciones, cambios de clave, la cabecera de la bóveda y los mensajes de Sync) pasa por miles de versiones alteradas: un bit cambiado, un corte, bytes de más. Ninguna puede abrirse ni tumbar la app, como probar una cerradura no solo con las cinco ganzúas del cerrajero sino con miles de llaves casi correctas.
- **Estas pruebas ya encontraron un fallo real, corregido en esta versión.** Al comprobar un cambio de clave, la app miraba la firma del dueño y a quién iba cada sobre, pero no el contenido de cada sobre. Un servidor deshonesto podía alterar el sobre de una persona y los demás miembros daban el cambio por bueno; solo esa persona lo rechazaba al abrirlo. No entraba ninguna clave falsa, pero ahora cualquier cambio lo rechazan todos.
- **La CI revisa las bibliotecas que usa la app**, en cada cambio y cada lunes: fallos conocidos, bibliotecas abandonadas o retiradas, licencias que no sirven a una app cerrada y bibliotecas de fuera del registro oficial. En la primera pasada, la biblioteca de hash `sha2` estaba en una versión retirada por sus autores y volvió a la anterior, ya madura.

### v0.9.41: el servidor de sincronización ya no sabe cuánto miden tus notas y archivos

- **El servidor de Sync ya no sabe cuánto mide lo que escribes.** El cifrado ya ocultaba lo que dice cada nota, pero no su tamaño: un texto cifrado medía exactamente lo mismo que su contenido. Ahora, antes de cifrar, todo crece hasta uno de pocos tamaños, como sobres que se venden en pocos formatos: hasta 511 bytes todo pasa a 512 (el último byte guarda la marca del final), así que una edición de una letra y un párrafo corto se ven iguales; después, 1, 2 y 4 KiB; por encima, tamaños que crecen como mucho un 12% aproximadamente. Vale para las ediciones, los estados completos de las notas, la lista de notas y carpetas y los títulos que van en las invitaciones.
- **El tamaño exacto de los PDF también desapareció.** Un PDF pequeño cae en una franja, y uno de varios megabytes solo muestra cuántos trozos tiene. Antes, el tamaño exacto bastaba para reconocer un artículo público conocido.
- **Las notas, carpetas y archivos nuevos reciben ids aleatorios.** El id antiguo llevaba la hora en que se creó la nota, y se ve en una invitación. Las notas que ya existen conservan su id, que todavía muestra cuándo se crearon.
- **Todos tus dispositivos, y las personas con quienes compartes, deben actualizar a la vez.** Lo que sella la v0.9.41 no se abre en la v0.9.40 ni antes. El relleno vale para lo que se escribe desde la v0.9.41; lo que ya está en el servidor conserva su tamaño anterior hasta que se vuelva a escribir. Siguen a la vista, a propósito: la hora de cada edición, cuántas notas y archivos hay, quién comparte con quién y cuántos trozos tiene un archivo. El relleno ocupa algo de espacio: hasta 512 bytes por edición pequeña, como mucho un 12% en notas grandes y hasta 1 MiB más por PDF de varios trozos. Los detalles están en [docs/METADADOS.md](docs/METADADOS.md) (en portugués).

### v0.9.40: cada función antigua ahora dice lo que hace

- **Cada función antigua ahora tiene un comentario que dice lo que hace.** Nada cambia en la app para quien la usa: las pantallas, la sincronización, los archivos guardados y lo que va por la red son los mismos, porque solo entraron comentarios. A 584 funciones antiguas les faltaba explicación, repartidas por la app (los comandos que llaman las ventanas, la sincronización, las llaves, la voz, la búsqueda por sentido, "Pregunta a tus notas"), las ventanas, la base de datos local, las referencias bibliográficas y el servidor de sincronización. Cada una ganó de una a tres líneas en palabras sencillas: qué devuelve, cuándo falla y el porqué de lo que no es obvio, escritas después de leer la función. Seis comentarios que se habían quedado lejos de la función o del tipo que explican volvieron a su lugar. Quien trabaje en el código encuentra la explicación justo encima de cada función, y la línea de base bajó de 584 a 0: de aquí en adelante ninguna función queda sin comentario.

### v0.9.39: salió el resto del código repetido en Rust

- **Salió el resto del código repetido en Rust.** Nada cambia en la app para quien la usa: las pantallas, la sincronización, los archivos guardados y lo que va por la red son los mismos. Partes que estaban copiadas en el servidor de sincronización (la comprobación de cuenta cerrada, la verificación de las firmas de quitar un dispositivo y de cerrar la cuenta, los rechazos de una edición sellada con la llave equivocada, la lista de quién escucha cada cuenta), en el cliente de sincronización, en las referencias bibliográficas (la fecha y las partes de prueba de los PDF), en la base de datos local, en las pizarras y en las preparaciones repetidas de las pruebas ahora viven en un solo lugar, con nombre y explicación. Las pruebas de sincronización y del núcleo ganaron un módulo común con el dispositivo de prueba, la bóveda de prueba y el PDF de prueba. Cuando una de ellas tenga que cambiar, cambia una vez. El código repetido en Rust bajó de 2.827 a 1.671 líneas, y la línea de base fijó el nuevo número. Algunas repeticiones quedan a propósito: los modelos locales de "Pregunta a tus notas", de la búsqueda por sentido y de la voz (están en paquetes distintos, y unirlos pediría un paquete nuevo), los constructores de PDF de prueba copiados entre paquetes, el comienzo de las escrituras en Postgres (unirlo obligaría a pasar la transacción por clausuras), el bucle que reenvía el tráfico en las pruebas de sincronización (uno retiene el tráfico, el otro lo graba), los mensajes de error de los lectores de pizarra y de Mermaid (se parecen, pero son listas distintas) y pasos cortos repetidos dentro de una misma prueba, que se lee mejor entera.

### v0.9.38: salió el código repetido de las ventanas de la app

- **Salió el código repetido de las ventanas de la app.** Nada cambia en la app para quien la usa: las pantallas, los textos y los botones son los mismos. Partes que estaban copiadas entre las ventanas que entregan un trabajo al modelo (traducir, dibujar un diagrama, ordenar una pizarra, las herramientas de texto, completar la ficha y resumir un estudio) ahora viven en un solo lugar: el número del trabajo en curso, el "Detener" que alcanza solo ese trabajo, el aviso de que el modelo está cargando y la barra de progreso. Lo mismo vale para el estado de los modelos que se actualiza cada segundo (en "Pregunta a tus notas" y en "Voz"), para el marco y la barra de descarga de cada modelo, para las pantallas de recuperar la bóveda y de enlazar otra computadora y para las preparaciones repetidas de las pruebas. Cuando una de ellas tenga que cambiar, cambia una vez. El código repetido de la app bajó de 938 a 297 líneas en TSX y de 11 a 0 en TypeScript, y la línea de base fijó los nuevos números. Algunas repeticiones quedan a propósito: pasos cortos repetidos dentro de un mismo archivo de prueba, el estado de la búsqueda por sentido (no descarta una respuesta atrasada como las otras) y la parte de arriba de las filas de modelos de "Pregunta a tus notas" y de "Voz", que muestran campos distintos.

### v0.9.37: salió el código repetido de la app y de las tareas del modelo

- **Salió el código repetido de la app y de las tareas del modelo.** Nada cambia en la app para quien la usa. Partes que estaban copiadas en las tareas del modelo (traducir, dibujar un diagrama, ordenar una pizarra, las herramientas de texto, leer la referencia de un PDF y resumir un estudio) ahora viven en un solo lugar: la fila que deja una tarea a la vez usar el modelo, la revisión de que la bóveda no se cerró a mitad de camino y la lectura de la respuesta con límite de tamaño. Lo mismo vale para buscar la cabecera de la bóveda al enlazar otra computadora y para las preparaciones repetidas de las pruebas. Cuando una de ellas tenga que cambiar, cambia una vez. El código repetido en Rust bajó de 4.035 a 2.827 líneas, y la línea de base fijó el nuevo número. Algunas repeticiones quedan a propósito: modelos y constructores de PDF de prueba copiados entre paquetes distintos, y el orden de los mejores resultados de búsqueda en el núcleo, donde cada uno desempata a su manera.

### v0.9.36: salió el código repetido del núcleo de las notas

- **Salió el código repetido del núcleo de las notas.** Nada cambia en la app para quien la usa. Partes que estaban copiadas en dos o más lugares del núcleo (abrir la bóveda con la contraseña, cambiar las claves, adjuntar un PDF, enviar los pedazos de los archivos al servidor, sellar de nuevo un compartido) ahora viven en un solo lugar, con un nombre y una explicación. Cuando una de ellas tenga que cambiar, cambia una vez. El código repetido en Rust bajó de 4.741 a 4.035 líneas, y la línea de base fijó el nuevo número. Una repetición de 7 líneas queda a propósito: las dos firmas de los miembros de una nota se parecen, pero firman registros distintos.

### v0.9.35: salió el código que nadie usaba

- **Salió el código que nadie usaba.** Nada cambia en la app para quien la usa. Una limpieza quitó 13 funciones antiguas que nada llamaba, 4 pedidos de la app al núcleo que la pantalla ya no hacía (mover una carpeta, cambiar todo el texto de una nota y poner o quitar las formas de una pizarra de una en una; la pantalla usa hoy los caminos que envían los cambios juntos) y los 4 atajos de la app que llevaban a ellos. Son 180 líneas menos que leer y mantener. La revisión automática también ganó una regla nueva: falla cuando aparece una función pública de Rust que nadie llama, un atajo de la app sin uso o un pedido al núcleo que la pantalla nunca hace. Lo que queda sin uso a propósito (una función en camino) va a una lista con el motivo escrito. La lista empieza vacía.

### v0.9.34: el editor de pizarras ya tiene comentarios

- **El editor de pizarras ya tiene comentarios.** Nada cambia en la app para quien la usa. Es la tercera parte de la limpieza: las 177 funciones sin explicación del editor de pizarras (lo que guarda las formas, las dibuja, responde al ratón y al teclado, deshace y rehace, convierte diagramas Mermaid en formas y habla con la página) ahora dicen, justo encima, qué hacen. Las funciones antiguas sin comentario bajaron de 774 a 597, y la línea de base fijó el nuevo número. Las otras 597 llegan en las próximas partes.

### v0.9.33: el núcleo de las notas ya tiene comentarios

- **El núcleo de las notas ya tiene comentarios.** Nada cambia en la app para quien la usa. Es la segunda parte de la limpieza: las 161 funciones sin explicación del núcleo (lo que abre la bóveda, guarda y lista las notas, mantiene la lista que va a tus otros dispositivos, sincroniza, comparte y arma las portadas) ahora dicen, justo encima, qué hacen. Las funciones antiguas sin comentario bajaron de 935 a 774, y la línea de base fijó el nuevo número.

### v0.9.32: las funciones antiguas del cifrado y del disco cifrado ya tienen comentarios

- **Las funciones antiguas del cifrado y del disco cifrado ya tienen comentarios.** Nada cambia en la app para quien la usa. Es la primera parte de la limpieza prometida en la v0.9.31: las 105 funciones sin explicación de las dos partes más sensibles del código (la que cifra notas, claves y la bóveda, y la que guarda copias temporales cifradas en el disco) ahora dicen, justo encima, qué hacen y por qué. Quien las cambie después, persona o agente, las entiende antes. Las funciones antiguas sin comentario bajaron de 1.040 a 935, y la línea de base fijó el nuevo número. Las otras 935 llegan en las próximas partes.

### v0.9.31: el código ahora se vigila contra repetición, desperdicio y falta de explicación

- **El código ahora se vigila contra repetición, desperdicio y falta de explicación.** Nada cambia en la app para ti. En cada cambio, la revisión automática ahora también busca código repetido (el mismo fragmento en dos lugares), código redundante o ineficiente (copias innecesarias, rodeos que no hacen nada, partes que nadie usa) y funciones nuevas sin un comentario que diga qué hacen. Ese código funciona hoy, pero con el tiempo se vuelve un "monstruo" difícil de mantener; detectarlo pronto sale más barato.
- **Cómo funciona la vigilancia.** Lo que ya existe recibió una línea base: hoy hay 5.696 líneas repetidas y 1.040 funciones antiguas sin comentario. Estos números solo pueden bajar: un cambio que suba cualquiera de los dos falla, y quien quita repetición o comenta funciones antiguas fija la mejora. El código nuevo tiene más exigencia: copiar un fragmento que ya existe, o crear una función sin comentario, falla de inmediato, aunque el total siga por debajo de la línea base.
- **Una primera limpieza.** Para que las reglas nuevas pasen, se ajustaron unos 330 puntos del código sin cambiar lo que hace la app: copias de datos que no hacían falta, ramas repetidas, textos armados de forma más lenta, 31 elementos exportados que nadie usaba desde fuera y dos dependencias que nada usaba (una en Rust y una en la app).
- **Límites conocidos.** Las 1.040 funciones antiguas sin comentario lo irán recibiendo poco a poco, en cambios propios, parte por parte del código, para revisar cada una con calma. Las líneas repetidas de hoy (la mayoría en pruebas) también saldrán de a poco; la regla garantiza que no aumenten. La revisión de comentarios mira funciones; una regla difícil de seguir en medio de una función todavía depende de quien revisa.

### v0.9.30: ya puedes cambiar la clave maestra en la app, y tus otros dispositivos te acompañan

- **Ya puedes cambiar la clave maestra en la app.** Un botón nuevo en la barra lateral, "Cambiar la clave maestra", te guía en tres pasos: confirmas la contraseña, anotas las 24 palabras nuevas y las escribes de nuevo. Nada cambia hasta el último paso; cancelar antes deja vigentes las palabras antiguas. Sirve para cuando las palabras antiguas pudieron filtrarse: las claves nuevas no salen de ellas, y la app le pide al servidor de sincronización que cierre la cuenta antigua cuando este dispositivo logra conectarse. Hasta que el servidor lo confirme, la cuenta antigua sigue allí; si la conexión se corta antes, la app lo pide de nuevo en la siguiente. Un dispositivo que aún no entró en las claves nuevas y una copia de la bóveda hecha antes del cambio siguen abriéndose con las palabras antiguas, y lo que alguien ya vio o copió antes del cambio no vuelve a quedar protegido.
- **Tus otros dispositivos vuelven con las palabras nuevas y traen lo que solo ellos tenían.** Un ordenador que estaba apagado durante el cambio encuentra la cuenta antigua cerrada. Muestra "Cuenta cerrada" y abre una ventana que pide las 24 palabras nuevas y su propia contraseña. Al entrar, trae lo que solo él tenía: ediciones aún no enviadas, notas nuevas y PDF adjuntos. Una nota que otro dispositivo borró a propósito sigue borrada, y un PDF que ambos tenían no se duplica. Palabras o contraseña incorrectas no cambian nada. Si las claves cambian otra vez antes de que el dispositivo termine de traerlo todo, lo que faltaba va a las claves más nuevas, y dos versiones distintas del mismo artículo se guardan las dos. Lo que queda fuera (portadas, la organización de las notas, ediciones en notas que otros compartieron contigo) está en los límites conocidos más abajo.
- **El aviso de "un miembro cambió de claves" ya tiene pantalla.** Cuando alguien de una nota tuya cambia de claves, el aviso aparece en "Compartidos conmigo", con su número de seguridad nuevo y las notas en las que está. Aceptar quita la identidad antigua de esas notas (con clave nueva) y las comparte de nuevo con la nueva; rechazar descarta el aviso. Aceptar necesita conexión, y un aviso disputado por otro solo puede rechazarse.
- **Lo que trae un dispositivo sale enseguida.** Después de que un dispositivo vuelve con las palabras nuevas, lo que solo él tenía empieza a salir hacia tus otros dispositivos justo después de cada lectura del servidor, en vez de esperar una o más vueltas del reloj de 5 segundos de la sincronización; cuánto tarda en llegar depende de la conexión. Lo mismo vale para las ediciones hechas sin internet: salen en cuanto la nota se ha leído del servidor.
- **Límites conocidos.** Los cambios de nombre, de carpeta y los fijados hechos solo en el dispositivo antiguo en notas que siguen existiendo no se traen; el contenido sí. Las portadas de las notas tampoco. Las notas que otros compartieron contigo esperan a que el dueño acepte tu aviso y las comparta de nuevo; las ediciones que hiciste en ellas y aún no habían salido solo llegan si el dueño te la comparte de nuevo como editor. En Windows, cambiar la clave maestra y volver con las palabras nuevas todavía no funcionan: allí la app aún no puede confirmar que el archivo nuevo llegó al disco, y prefiere negarse a arriesgar una bóveda que no abra tras un corte de luz. Eso forma parte del trabajo de llevar la app a Windows. Ambos dispositivos necesitan la v0.9.30 o más nueva. Vincular un dispositivo nuevo justo después de activar la sincronización puede tardar unos segundos, porque las palabras abren la bóveda en otro lugar solo cuando toda la lista de notas ya está en el servidor; si dice que el servidor no conoce las palabras, basta con intentarlo de nuevo.

### v0.9.29: quinto paso para cambiar la clave maestra, las notas que otros compartieron contigo también te siguen

- **Quinto paso para cambiar la clave maestra: las notas que otras personas compartieron contigo también te siguen.** Una bóveda con notas recibidas de otros ya puede cambiar sus claves. Después del cambio, la app envía a cada dueño de esas notas un aviso firmado por tu identidad antigua y por la nueva, la misma "tarjeta de cambio de dirección" de la versión anterior, ahora en sentido contrario. Mientras tanto sigues leyendo tu copia.
- **El dueño decide.** El aviso llega al dueño como una solicitud aparte, no como una invitación. Al aceptarlo, su app quita tu identidad antigua de la nota (la nota recibe una clave nueva, así que quien robó la clave antigua no lee nada escrito desde entonces) y la comparte de nuevo con tu identidad nueva, con el mismo rol. Recibes esa invitación como una mudanza del dueño que ya conoces, la aceptas y las ediciones vuelven a ir y venir. El contacto nuevo conserva el nombre que el dueño te dio, pero empieza sin verificar.
- **Los mismos cuidados contra una clave robada.** Dos avisos que llevan a la misma persona a identidades distintas quedan retenidos hasta que el dueño rechace el equivocado; un aviso cuya firma no cuadra, enviado desde otra cuenta que no sea la de la identidad nueva, o de alguien que no está en ninguna nota del dueño, se descarta sin cambiar nada.
- **El cambio espera a los avisos.** Mientras un aviso tuyo no haya llegado al servidor, o el dueño no haya terminado de compartir de nuevo una nota tras aceptar el aviso de alguien, un nuevo cambio de claves espera. Un aviso que el servidor nunca acepta (la cuenta del dueño puede estar cerrada) se abandona tras cinco conexiones.
- **Todavía sin pantalla.** Ni el cambio ni la respuesta al aviso tienen pantalla en la app todavía; llegan en la parte 3. Quien recibe el aviso necesita Quark Notes v0.9.29 o más nuevo: una app más antigua rechaza el aviso sin cambiar nada, y quien cambió de claves se queda sin las ediciones nuevas de esa nota hasta que el dueño actualice.

### v0.9.28: cuarto paso para cambiar la clave maestra, las notas que compartes te siguen a la identidad nueva

- **Cuarto paso para cambiar la clave maestra: las notas que compartes te siguen a la identidad nueva.** Una bóveda que comparte tus notas con otras personas ahora también puede cambiar sus claves. Después del cambio, la app vuelve a invitar, desde la cuenta nueva, a cada persona que estaba en tus notas, con el mismo papel (lector o editor) y la clave nueva de la nota. Quien estaba en tu lista sigue en ella, también en tus otros dispositivos.
- **La invitación lleva una tarjeta de cambio de dirección.** Dentro va un aviso firmado dos veces, por tu identidad antigua y por la nueva, que dice "mi identidad nueva es esta". La app de quien la recibe comprueba las dos firmas y que la identidad antigua sea de verdad la dueña de esa nota. En la bandeja de entrada, la invitación aparece como una mudanza de la persona que ya está allí, con el nombre que le diste; al aceptarla, la nota pasa a la cuenta nueva sin convertirse en una copia, y las ediciones vuelven a ir y venir. El contacto nuevo hereda el nombre, pero empieza sin verificar: comparar en persona el número de seguridad nuevo sigue siendo lo que prueba que fuiste tú.
- **Dos mudanzas que se contradicen esperan.** Quien robara tu clave antigua podría firmar una tarjeta que mande a tus contactos a otra identidad. Si llegan dos invitaciones que mudan a la misma persona a lugares distintos, ninguna se acepta hasta que quien las recibe rechace la equivocada; y cuando ya se siguió una mudanza, cualquier otra para la misma identidad antigua queda retenida. Una tarjeta cuya firma no cuadra, de alguien que no es el dueño de la nota o enviada por otra persona que no sea la identidad nueva, no mueve nada.
- **Quien recibe necesita la app actualizada.** Para seguir la mudanza, la otra persona necesita Quark Notes v0.9.28 o posterior. Una app más antigua rechaza la invitación, porque no viene de la identidad que conoce, y la nota queda atada a la cuenta antigua hasta que actualice y reciba la invitación de nuevo.
- **Todavía no para notas que otras personas compartieron contigo.** Avisar a los dueños de esas notas de tu identidad nueva es la parte siguiente (2c-2). Hasta entonces, el cambio sigue rechazado en ese caso, con un mensaje claro, y también mientras haya una invitación sin respuesta, un cambio de miembros aún de camino al servidor o una nota compartida cuya lista de personas este dispositivo todavía no comprobó con el servidor (basta con conectarse).

### v0.9.27: tercer paso para cambiar la clave maestra, la bóveda que sincroniza pasa a la cuenta nueva

- **Tercer paso para cambiar la clave maestra: la bóveda que sincroniza pasa a la cuenta nueva.** El cambio de claves ahora sirve también para bóvedas que ya sincronizaron. La primera conexión después del cambio solo cierra la cuenta antigua en el servidor, con una solicitud que la app firmó antes del cambio, cuando aún tenía a mano la identidad antigua. Luego la app se vuelve a conectar sola, y es esa segunda conexión la que entra como la cuenta nueva y le envía todo. Cada una de tus notas recibe una clave nueva que solo la identidad nueva recibe, y este dispositivo recibe una clave de dispositivo nueva. La frase antigua deja de vincular dispositivos; la nueva pasa a vincularlos.
- **Tus otros dispositivos tienen que entrar de nuevo.** Cuando la cuenta antigua se cierra, sus otros dispositivos se desconectan y muestran que la cuenta fue cerrada. Para seguir sincronizando en ellos, vincúlalos de nuevo con la frase nueva. La pantalla que guía esto llega en la parte 3.
- **Un corte a mitad de camino sigue sin estropear nada.** Si el dispositivo se apaga después del cambio y antes de preparar la cuenta nueva, la siguiente conexión termina la preparación antes de decirle nada al servidor. Si la conexión se cae antes de que el servidor confirme el cierre, la app lo intenta de nuevo en la siguiente.
- **Todavía no para bóvedas que comparten notas.** Una bóveda que comparte notas, que recibió notas de alguien, que tiene un compartido en camino o una invitación sin respuesta sigue rechazando el cambio, con un mensaje claro: pasar esos compartidos a la identidad nueva es la parte 2c.
- **Cambiar de servidor espera al cierre.** Mientras la cuenta antigua no se haya cerrado en el servidor actual, la app no deja pasar a otro servidor, porque la solicitud de cierre iría al lugar equivocado; basta con conectarse una vez al servidor actual. Un segundo cambio de claves también espera ese cierre.
- **Los adjuntos tienen que terminar de descargarse antes.** Si algún PDF de otro dispositivo todavía no llegó entero a este, el cambio espera, con un mensaje claro: cerrar la cuenta antigua borra del servidor lo que aún estaba allí, y la cuenta nueva no podría entregar ese archivo.
- **Un dispositivo revocado no traba el cierre.** Si otro dispositivo revocó este mientras estaba apagado, el cierre funciona igual: la app entra en la cuenta antigua con una clave hecha solo para eso, que ninguna revocación conoce.
- **El mismo PDF añadido en dos dispositivos a la vez sigue en los dos lugares.** En ese caso el archivo aparece dos veces en la lista, con dos nombres internos, pero cada dispositivo guarda una sola copia. Al cambiar las claves, y también al cambiar de servidor, las dos entradas pasan al lugar nuevo, y este dispositivo vuelve a enviar, desde la copia que tiene, las partes de la que no guarda. Así, un dispositivo que solo tenga la otra puede seguir abriéndola, incluso después de que se borre la primera. Antes, cambiar de servidor dejaba esa segunda entrada sin sus partes en el servidor nuevo.
- **Una conexión abierta durante el cambio se detiene.** Si la app está conectada en el momento del cambio, esa conexión se detiene en vez de enviar algo de la cuenta nueva por la conexión de la antigua, y la siguiente sigue el orden correcto: primero cierra, después entra en la nueva.
- **Los archivos conservan la clave que ya tenían.** Un PDF no cambia después de añadirlo, así que quien tenía la clave antigua ya podía leerlo antes del cambio, y cambiar su clave no ocultaría nada. Su clave se vuelve a cerrar con la clave maestra nueva, y los archivos añadidos después del cambio reciben claves nuevas.

### v0.9.26: segundo paso para cambiar la clave maestra, el cambio en tu propio dispositivo

- **Segundo paso para cambiar la clave maestra: el cambio en tu propio dispositivo.** La app ya sabe cambiar todo el árbol de claves de una bóveda: clave maestra nueva, identidad nueva, frase de recuperación nueva, y la clave de la base de datos y las claves de cada nota y de cada archivo cerradas de nuevo. La contraseña sigue siendo la misma. El cambio ocurre en dos tiempos, para que la frase nueva quede anotada antes de que algo dependa de ella: primero la app comprueba la contraseña y muestra la frase nueva; todavía no cambió nada. Después escribes la frase de vuelta, lo que prueba que la anotaste, y solo entonces la bóveda pasa a las claves nuevas. Desde ahí la frase antigua ya no abre nada en esta bóveda.
- **Un corte de luz en medio del cambio no estropea la bóveda.** La base de datos se copia ya bajo la clave nueva, y la original queda intacta hasta que la copia ocupa su lugar en una sola operación. Si el dispositivo se apaga antes, la bóveda abre como estaba y el cambio se descarta; si se apaga justo después, la próxima apertura termina el cambio sola, con la contraseña, con la frase nueva o incluso con la antigua.
- **Todavía sin pantalla, y solo para bóvedas que nunca sincronizaron.** Esta parte está en el núcleo de la app; el botón llega en la parte 3. Una bóveda que ya sincronizó tiene una cuenta en el servidor ligada a la identidad antigua, y llevarla a la cuenta nueva es la próxima parte (2b); hasta entonces la app rechaza el cambio en esas bóvedas con un mensaje claro. Después viene la 2c, que avisa a tus contactos y devuelve las notas compartidas.

### v0.9.25: primer paso para cambiar la clave maestra de la cuenta

- **Primer paso para cambiar la clave maestra de tu cuenta.** Hoy, si alguien copia tu clave maestra, cambiar la contraseña no sirve: la contraseña solo vuelve a cerrar la misma clave. La solución elegida es el cambio completo: clave maestra, identidad y frase de recuperación nuevas, con tus notas y comparticiones llevadas a la cuenta nueva. Esta versión trae la primera parte, en el servidor: una cuenta antigua puede cerrarse para siempre, a pedido firmado por la propia cuenta. El servidor desconecta todos sus dispositivos, borra lo que guardaba de la cuenta (notas cifradas, encabezados, invitaciones que la esperaban) y la rechaza desde entonces. Quien tenía una nota compartida por esa cuenta se queda con su copia, solo de lectura, como después de cualquier retiro, y lo que ya había enviado a otras personas sigue con ellas. El cambio en sí, en la app, llega en las próximas versiones.
- **Actualiza el servidor y todos los dispositivos a la vez.** El servidor y la app pasan a hablar la versión 4 del protocolo; un dispositivo con una versión anterior de la app no se conecta a un servidor actualizado, ni al revés, hasta que los dos estén en la misma versión.
- **Quien es invitado de nuevo a una nota vuelve a recibirla siempre.** Si te retiraban de una nota compartida y te invitaban de nuevo enseguida, a veces tu dispositivo dejaba la nota detenida: las ediciones nuevas no llegaban y aparecía "no permitido" sin motivo. Ahora el dispositivo vuelve a seguir la nota en cuanto llega la invitación, y un rechazo antiguo del servidor ya no aparece como error.

### v0.9.24: quien solo puede leer ya no puede escribir en una nota compartida, ni con ayuda del servidor (hallazgo 1 cerrado)

- **Quien solo puede leer una nota compartida ya no puede escribir en ella, ni con ayuda del servidor.** Lectores y editores reciben la misma clave de la nota, así que hasta ahora solo el servidor impedía que un lector escribiera. Ahora cada edición sale firmada por quien la escribió, y la edición de un editor lleva un "carné" firmado por ti, como responsable de la nota, válido solo para esa nota, esa clave y esa persona. Los dispositivos aceptan una edición solo si viene de ti o trae tu carné; una edición sin firma, sin carné, con un carné hecho por otra persona o alterada por el camino queda fuera, y la nota sigue sincronizando. Al cambiar el papel de alguien, la nota cambia de clave, para que el carné de quien pasó a lector deje de valer. Las notas compartidas antes de esta versión pasan a una clave firmada la primera vez que tu dispositivo las sincroniza; lo escrito antes sigue legible como historial. Cada edición crece unos 130 bytes (unos 260 si es de un editor).
- **Actualiza todos tus dispositivos.** Una versión anterior de la app no lee las ediciones firmadas ni el nuevo cambio de clave; hasta actualizarse, las ediciones nuevas de las notas compartidas no aparecen en ella, y las ediciones que envíe a una nota ya firmada quedan fuera.
- **Límites que quedan.** Con un servidor deshonesto, alguien que tenga una clave antigua de la nota, de antes del paso a la clave firmada, aún puede añadir una edición sin firma a esa parte antigua del historial, y un exeditor puede añadir una edición bajo una versión antigua de la clave para la que aún conserva un carné. Un servidor honesto rechaza las dos, porque no acepta ediciones selladas con una clave más antigua que el último cambio de clave.

### v0.9.23: quien invitas después de un cambio de clave lee toda la nota

- **Quien invitas después de quitar a alguien lee toda la nota.** Cuando quitabas a alguien de una nota compartida, la nota cambiaba de clave, y quien invitabas después recibía solo la clave nueva: lo escrito antes del cambio quedaba ilegible para esa persona. Ahora la invitación lleva también las claves antiguas, cada una cerrada dentro de la clave nueva, y la persona lee todo el historial, como en cualquier documento compartido. Quien ya tenía algunas de esas claves (alguien invitado de nuevo) conserva las que tenía y recibe solo las que faltan. Una invitación cuyas claves antiguas fueron alteradas por el camino se rechaza entera, sin guardar nada, y sigue abierta para una invitación buena. Quien ya había aceptado una invitación de una versión anterior de la app recupera el historial con la siguiente invitación: la app vuelve a leer la nota desde el principio. Queda un límite: en una nota que cambió de clave unos cientos de veces, la invitación lleva solo las claves más recientes, para caber en el tamaño que acepta el servidor, y la parte más antigua del historial queda fuera.
- **Abrir varias bóvedas a la vez justo al iniciar ya no falla.** En una prueba del CI, de vez en cuando una bóveda no abría con el mensaje de que el cifrado de la base de datos aún no estaba listo. La causa era una carrera dentro de la biblioteca de base de datos cifrada: la primera vez que la app la usa, se prepara en dos pasos, y una segunda apertura que llegaba entre ambos encontraba el cifrado aún sin iniciar. Ahora la app espera una vez a que la biblioteca termine de prepararse antes de la primera apertura, y solo entonces abre bóvedas.

### v0.9.22: la lista de compartidos viaja entre tus dispositivos (hallazgo 15 cerrado)

- **Las personas que invitas aparecen en todos tus dispositivos.** Antes, la lista de personas con acceso a una nota compartida quedaba solo en el dispositivo donde hiciste la invitación. Si otro dispositivo cambiaba la clave de la nota (al quitar a alguien, por ejemplo), la persona invitada en el primero no recibía la clave nueva y perdía el acceso sin que nadie lo notara. Ahora cada invitación, eliminación y cambio de rol viaja con la nota, firmado por ti, y todos tus dispositivos llegan a la misma lista. Dos dispositivos que deciden al mismo tiempo no borran la decisión del otro; si los dos cambian el rol de la misma persona a la vez, gana el más restringido (solo lectura). Una decisión sin tu firma se ignora. Un cambio de rol aparece en tus otros dispositivos solo después de que el servidor lo aplicó, y se vuelve a enviar si la conexión se corta a mitad. Si un dispositivo cambia la clave sin saber de una invitación hecha en otro, él mismo entrega la clave nueva a esa persona en cuanto se entera. Queda un límite: quitar a alguien requiere conexión, pero si la conexión se corta antes de que la eliminación llegue al servidor, tus otros dispositivos solo la reciben cuando ese dispositivo vuelve a conectarse; hasta entonces, un cambio de clave hecho en otro dispositivo aún incluye a esa persona, y cuando la eliminación llega, el siguiente cambio de clave la deja fuera.

### v0.9.21: un disco de borrador cifrado y el hallazgo 14 cerrado

- **Disco de borrador cifrado en Rust.** Una pieza nueva, `qn-disco`, pasa a ser el único lugar donde la app puede dejar un archivo en el disco por un tiempo (una exportación grande en preparación, una página renderizada). Todo entra cifrado, con una clave que solo existe en memoria y muere cuando la bóveda se cierra: lo que quede en el disco tras una caída es ruido, y la app intenta borrar la carpeta al cerrar y otra vez al abrir (solo los restos de la propia bóveda); un archivo que no salga en el momento queda donde está, cifrado, y la próxima apertura lo vuelve a intentar. Una copia que eliges guardar fuera de la bóveda, como un PDF en Descargas, no pasa por él: sale sin cifrar, después de un aviso. Dos ventanas abiertas en la misma bóveda tienen cada una su sesión, y una nunca borra los archivos de la otra. Lo probamos con ataques (un byte cambiado, un trozo cortado, movido, cambiado por el de otro archivo o repetido, un archivo que dice tener cero trozos, el archivo de otra sesión, enlaces simbólicos y duros y una tubería plantados para que la app borre, sobrescriba o se quede colgada con archivos fuera de la carpeta, la carpeta cambiada por un enlace después de abierta) y con carga (2.000 archivos escritos y leídos por 8 hilos a la vez; 64 MiB escritos en unos 0,2 s). Ningún ataque pasó.
- **Nada en claro en la carpeta de la bóveda.** Una prueba nueva escribe una nota, adjunta un PDF, busca, escribe en el disco de borrador y luego busca el texto en todos los archivos de la carpeta de la bóveda, con ella abierta y después cerrada. No encuentra nada.
- El hallazgo 14 del modelo de amenazas queda cerrado en cuatro frentes. Memoria: el modo de seguridad de memoria de SQLCipher queda activado y la caché de la base bajó a 512 KiB; en una bóveda de 16 MiB, abrir pasó de 34 a 47 ms, buscar de 30 a 41 ms y guardar en cada tecla de 26 a 36 ms, cerca de un 40% más e imperceptible en el uso. Una prueba de ataque a la memoria lee la memoria del propio proceso buscando el texto y la clave: tras cerrar la bóveda, ninguna copia; la clave en texto nunca aparece, ni con la bóveda abierta. Queda el límite propio del funcionamiento: con la bóveda abierta, las páginas en uso están descifradas en memoria. Volcados de memoria: una caída de la app, o de un programa que ella inicia (el motor de Quarkdown, el modelo local), ya no hace que el sistema escriba un archivo de volcado con la clave o el texto de las notas: el límite queda en cero y no se puede volver a subir, cuando el sistema acepta el cambio (si lo rechaza, la app avisa en el registro y ese límite no vale). Queda un límite: cuando el sistema entrega las caídas a un programa recolector (systemd-coredump, apport), es el recolector quien decide qué guarda. La app misma sigue protegida, porque el sistema no entrega nada de un proceso marcado como no volcable, y la app se marca así al iniciar (si el sistema lo rechaza, la app deja un aviso en el registro y esta protección no vale); para los programas que ella inicia, la decisión es del recolector. Ventana sin perfil: la ventana de la app ya no guarda caché, cookies ni almacenamiento del navegador en el disco. Copia sin cifrar solo con aviso: guardar la copia de un PDF en Descargas ahora pide confirmación y explica que sale de la bóveda sin cifrar; el archivo guardado solo lo puede leer tu usuario. La exportación de referencias también avisa. La selección del tablero copiada al portapapeles todavía no avisa.
- El disco de borrador nunca impide que la bóveda se abra: si la carpeta de borrador no abre, la bóveda se abre igual y solo lo que necesite el borrador avisa el motivo, sin recurrir nunca a archivos en claro.
- El aviso antes de guardar la copia de un PDF desaparece cuando cambias de nota, para no guardar por error el adjunto de la nota anterior.
- La cabecera de la bóveda ahora se escribe hasta el disco antes de sustituir a la anterior, así que un corte de luz a mitad de camino no deja una cabecera vacía en su lugar.

### v0.9.20: una revisión pieza por pieza del cifrado

- Fase 10, tercera entrega, primera parte: una revisión pieza por pieza del cifrado, escrita en portugués en `docs/REVISAO-DAS-PRIMITIVAS.md`. Comprobamos que ningún número aleatorio del cifrado se repite, que cada texto cifrado queda atado a su nota y a su versión de clave, que el Argon2id que protege la contraseña cumple todas las recomendaciones actuales de OWASP y que los cambios de clave y las firmas nunca se confunden entre sí.
- Cuando se quitaba a alguien de una nota compartida, un editor que estaba sin conexión podía, al volver, enviar las ediciones hechas sin conexión todavía con la clave antigua, que la persona quitada conoce. Ahora el dispositivo lee primero los cambios de clave que llegaron mientras estaba fuera y solo después envía, ya con la clave nueva (hallazgo 12 del modelo de amenazas). Queda un límite: un servidor deshonesto aún puede ocultar el cambio de clave o saltarse las comprobaciones descritas abajo.
- También cerramos el caso que quedaba, el de quien estaba en línea: un cambio de clave podía cruzarse con una edición que ya iba en camino, y esa edición quedaba guardada con la clave antigua. Ahora el servidor rechaza cualquier edición sellada con una clave más vieja que el último cambio de clave de la nota y avisa al dispositivo, que espera la clave nueva y envía la misma edición otra vez, ya con ella. Y quitar a un miembro solo se envía después de que el servidor guarda el cambio de clave; hasta que el servidor lo confirma, queda guardado en el dispositivo y se envía otra vez en cada conexión, así que no queda ventana entre los dos ni se pierde si la red se cae a mitad. Lo probamos con un servidor real, bajo carga (8 editores y 320 ediciones mientras la clave cambia 5 veces) y con ataques simulados: un miembro quitado, un editor que intenta anunciar un cambio de clave, cambios de clave malformados y mil ediciones viejas seguidas. Ninguna edición con clave vieja entró.
- También cerramos el truco de un editor que sigue siendo miembro y envía una edición con una versión de clave inventada, mayor que cualquier cambio, para dejar a los demás dispositivos parados esperando una clave que nunca llegaría. Ahora, en cuanto la nota tiene un cambio de clave guardado, el servidor rechaza las versiones que ningún cambio anunció (en una nota cuya clave nunca cambió el servidor no tiene con qué comparar, y quien las frena es el dispositivo), cada dispositivo usa una clave nueva solo después de que el servidor guardó su cambio, y un dispositivo que aun así reciba una edición así la salta con un aviso y sigue sincronizando. Tampoco se puede ya volver a compartir una nota mientras el servidor no haya confirmado una salida de ella (la salida llegaría después y desharía la invitación), ni compactar su historial antes de que la clave nueva esté guardada. Y si tienes dos dispositivos, una salida hecha en uno de ellos que llegue tarde al servidor ya no deshace un compartir que el otro dispositivo hizo después: la salida lleva consigo el punto del historial en el que cambió la clave, y el servidor solo saca a quien fue invitado antes de ese punto. Y la invitación hecha desde el otro dispositivo ya no entrega una clave vieja: le dice al servidor qué clave lleva, el servidor la rechaza si la nota ya tiene una más nueva, y la clave sale solo después de que el servidor concedió el acceso. Si se rechaza, la app te pide volver a compartir cuando la nota se haya sincronizado.
- La revisión automática del PR encontró diez puntos en cómo dos de tus dispositivos cambian una clave, y los cerramos todos antes de fusionar. El principal: si dos de tus dispositivos cambiaban la clave de una nota en el mismo instante (por ejemplo, los dos quitando a alguien), podían quedar dos claves distintas para la misma versión, y un dispositivo dejaría de leer lo que escribe el otro. Ahora el servidor guarda un solo cambio por versión; el dispositivo que llega después descarta el suyo, toma el del otro y cambia la clave otra vez encima, dejando fuera a la persona quitada. Una invitación o una clave en camino que se cruce con un cambio hecho en el otro dispositivo tampoco entrega ya una clave vieja: el servidor la devuelve, y la app la sella de nuevo con la clave nueva o, si quitaron a la persona entretanto, no entrega nada. Cambiar el rol de alguien ya no readmite a quien acaba de ser quitado, y una invitación rechazada devuelve a la persona el rol que tenía. Al cambiar de servidor, la app anuncia allí la clave más nueva antes de enviar cualquier edición, para que nada salga con la clave original, que alguien quitado todavía conoce. Lo probamos con un servidor real y dos ordenadores de la misma persona quitando a alguien a la vez, en tres rondas: la disputa ocurrió en todas, y los dos terminaron siempre con la misma clave y sin la persona quitada.
- Una segunda ronda de la revisión encontró tres casos más, también cerrados antes de fusionar. Si tus dos dispositivos quitaban a personas distintas a la vez (uno quita a Carol, el otro a Bia), el cambio de clave rehecho encima podía devolver la clave a quien el otro dispositivo quitó. Ahora, cuando un dispositivo lee un cambio hecho en el otro que dejó fuera a alguien, quita a esa persona de su lista también, con un aviso, y no cambia la clave antes de leer ese cambio. Si el cambio a otro servidor se detenía a mitad (la app se cerró, el disco se llenó), la app podía hablar con el servidor nuevo usando lo que el antiguo había confirmado; ahora el cambio se retoma desde el principio antes de cualquier conversación. Y una invitación devuelta por un servidor atrasado espera e intenta de nuevo en la próxima conexión, en lugar de perderse.
- Una tercera ronda de la revisión encontró nueve puntos, todos cerrados antes de fusionar. El manifiesto, que lleva las claves de las notas a tus otros dispositivos, solo lleva una clave nueva después de que el servidor guardó su cambio; antes, una clave aún sin confirmar (y que podía ser rechazada) ya llegaba al otro dispositivo. Al cambiar de servidor, si el servidor nuevo rechaza el anuncio de la clave que la nota ya usa, la app ya no borra esa clave, con la que están selladas las ediciones. Una invitación que el servidor devolvió por una clave nueva hecha en el otro dispositivo solo se sella de nuevo después de que la app lee el cambio de esa clave, porque puede haber dejado fuera a la persona; las invitaciones nuevas esperan igual. Una invitación todavía en camino durante un cambio de servidor va al servidor nuevo sellada con la clave anunciada allí, en lugar de ser rechazada y perderse. Dos invitaciones seguidas a la misma persona, ambas rechazadas, ya no la dejan en la lista con el rol de la primera. En el servidor, la última versión de clave posible ya no desborda la cuenta, y un segundo proceso del servidor de sincronización sobre la misma base de datos ahora se rechaza al arrancar, porque las comprobaciones de clave dependen de un solo proceso por base (correr varios, en varias máquinas, queda para cuando esas comprobaciones se hagan dentro de la base). También comprobamos que quien perdió acceso a una nota ya no puede leerla, y la prueba de dos dispositivos quitando a alguien a la vez ahora fuerza la disputa en cada ronda, en lugar de depender del tiempo.
- Una cuarta ronda encontró cuatro puntos más, también cerrados antes de fusionar. Si cambiabas de servidor y volvías (o si un cambio se retomaba después de cerrarse la app) antes de que el servidor confirmara el anuncio de la clave, la app olvidaba que esa clave ya estaba en uso y, ante un rechazo, borraba la clave con la que están selladas las ediciones; ahora la marca se queda mientras el anuncio espera en la cola. Si la clave más nueva de una nota había llegado por el manifiesto antes de que la app leyera su cambio, cambiar de servidor podía entregar esa clave a quien el cambio había dejado fuera, porque el servidor nuevo nunca mostraría el cambio; ahora, en ese caso, la app quita de la nota a quienes estaban antes de esa clave, junto con las invitaciones en camino para ellos, y avisa en la próxima conexión para compartir de nuevo con quien deba seguir. En el servidor, si la base de datos corta la conexión que garantiza un solo proceso de sincronización y un segundo proceso toma el control, el primero ya no puede grabar nada (cada grabación comprueba quién tomó el control por última vez) y se apaga solo. Y dejamos registrado, con una prueba, el límite del hallazgo 15 descrito justo abajo.
- Una quinta ronda encontró tres puntos más, también cerrados antes de fusionar. Una invitación en camino mientras la eliminación de otra persona cambiaba la clave podía ser rechazada (y la persona quitada de la lista) cuando el cambio llegaba primero al servidor, incluso después de cambiar de servidor; ahora la invitación espera a que ese cambio se guarde (o pierda frente al de otro dispositivo) y va sellada con la clave que valió. Si invitabas a la misma persona dos veces seguidas y solo la primera invitación pasaba, desaparecía de tu lista aunque tenía acceso; ahora se queda con el rol que le dio el servidor, incluso cuando la respuesta a la primera invitación se perdió con la conexión y otro dispositivo cambió la clave antes de que volvieras a conectar (al rechazar una invitación, el servidor ahora dice qué rol tiene la persona). Y una eliminación que espera para rehacer el cambio de clave ya no detiene la sincronización cuando llega una clave todavía más nueva antes de su cambio.
- Queda un punto abierto, registrado como hallazgo 15: la lista de miembros de una nota se guarda en cada dispositivo y no viaja entre tus dispositivos. Quien fue invitado en un dispositivo queda fuera de un cambio de clave hecho en el otro y pierde acceso a lo que se escriba después, hasta que lo inviten de nuevo. Corrigiendo lo que dijimos antes, el riesgo no depende de un servidor deshonesto. Mientras la eliminación hecha en un dispositivo todavía no llegó al servidor, un servidor honesto sigue entregando a la persona quitada todo lo que se grabe en la nota, incluido un cambio de clave y ediciones hechas después por el otro dispositivo, que todavía la lista. Tus dispositivos reducen ese riesgo, pero no lo cierran del todo: ninguno guarda un cambio de clave sin haber leído antes el más nuevo del registro (si un dispositivo intenta un cambio que compite con otro ya guardado, el servidor lo rechaza, y el dispositivo lee el ganador y rehace su cambio encima), y quien quedó fuera de él sale de la lista. Queda una ventana. Si el otro dispositivo, que todavía lista a la persona, guarda su cambio de clave antes de que tu eliminación llegue al servidor, la persona recibe esa clave y puede leer lo que se escriba con ella hasta que se guarde el cambio rehecho encima, que la deja fuera. El dispositivo donde hiciste la eliminación no escribe nada con esa clave mientras tanto. La corrección definitiva (una lista de miembros firmada por el dueño, que viaja en el manifiesto) llega en el próximo PR.
- **Al actualizar:** el protocolo de sincronización pasó a la versión 3. El servidor y la app deben actualizarse juntos; una app antigua no habla con un servidor nuevo, ni al revés.
- Varias copias de claves quedaban olvidadas en la memoria después de usarse: la salida de Argon2id, la frase de recuperación ya interpretada, la clave de la base local como texto y las claves de notas, adjuntos y del dispositivo a mitad de la conversión. Ahora todas se borran justo después de usarse.
- Una prueba confirma ahora que un dispositivo nuevo, si el servidor le entrega una cabecera de antes de un cambio de contraseña, no hereda la contraseña antigua: al unirse, siempre sella la clave con la nueva (hallazgo 13).
- La revisión abrió un hallazgo nuevo de gravedad baja: SQLite, debajo de la base cifrada, deja en la memoria copias breves que no borra. Borrarlas haría la base tres veces más lenta, así que la decisión queda registrada como abierta (hallazgo 14).

### v0.9.19: una comprobación automática de que no hay nada en claro en el servidor

- La segunda entrega de la fase 10 es una prueba automática que busca filtraciones de lo que escribes. En cada cambio de código, la CI monta dos dispositivos de una persona y uno de otra, escribe frases únicas en cada tipo de contenido (nombre de carpeta, título y texto de nota, texto con acentos, pizarra, nombre y contenido de PDF, conversación con la IA, recuerdo, referencia bibliográfica, plantilla de portada, nombre de contacto, una nota compartida y la edición de quien la recibe), sincroniza todo con un servidor real y graba cada byte que pasa por la red. Después busca cada frase en el tráfico, en la base de datos del servidor y en los archivos de los tres cofres. Una sola aparición rechaza el cambio. La prueba cubre esas frases y ese escenario, no cualquier texto por cualquier camino, pero es la primera vez que la promesa de "nada en claro" queda vigilada por la CI.
- Para que no sea una prueba que pasa por estar ciega, comprueba que ve: el nombre del servidor, que viaja en claro a propósito, tiene que encontrarse, y cada registro de 64 bytes o más que guarda el servidor (contenidos cifrados, cabeceras y claves) tiene que aparecer en el tráfico WebSocket descifrado. La identidad de cada cuenta, que el servidor guarda como dos claves públicas unidas, cuenta cuando aparecen las dos mitades. También comprobamos a mano que falla cuando una frase se filtra a la red, a un cofre o a la base de datos.
- La prueba corre contra el servidor en memoria y contra Postgres 18 y pgrust. Los audios no entran porque la app nunca los guarda: la voz se transcribe en memoria, y lo que queda es el texto de la nota, que la prueba cubre.

### v0.9.18: la fase 10 empieza con el modelo de amenazas

- Empezó la fase 10, la auditoría del cifrado. Su primera entrega es el modelo de amenazas: una página que enumera quién podría intentar leer tus notas (el servidor de Sync, quien robe su base de datos, quien escuche la red, quien robe el portátil apagado o use el encendido, quien reciba una nota compartida, el proveedor de IA en la nube cuando lo activas) y dice, para cada uno, qué puede ver y qué no, señalando el código que respalda cada respuesta. La página está en portugués.
- La página trae trece hallazgos. Ninguno permite que el servidor, por sí solo, lea tu contenido; los que exponen algo requieren un servidor deshonesto que colabore con alguien que es o fue miembro de una nota, o acceso al dispositivo desbloqueado. Los dos más importantes: el rol de lector hoy lo garantiza el servidor, no el cifrado; y "eliminar para siempre" todavía no elimina las copias cifradas en el servidor. Cada hallazgo ya indica la entrega de la fase 10 que lo cerrará.
- Solo documentación: ningún código de la app cambió en esta versión.

### v0.9.17: el README se vuelve vitrina

- El README pasó a ser la vitrina del proyecto: abre con lo que hace Quark Notes y por qué es diferente, muestra cada parte de la app con las capturas (documentos y portadas, pizarra, IA local, biblioteca científica, compartir, seguridad e idiomas) y termina con cuatro comandos para empezar. Quedó con cerca de un cuarto de su tamaño.
- Las notas de versión que se acumulaban en el README ahora viven en los changelogs: esta página en español, sus hermanas en inglés y chino, y el CHANGELOG en portugués, que es la referencia.
- Las partes largas del README pasaron a páginas propias, en los cuatro idiomas: arquitectura, seguridad, cómo ejecutar, comparación con otras apps y próximos pasos.
- La comparación con otras apps ahora dice que la IA y la voz de Quark Notes ya funcionan en el dispositivo; antes todavía decía "planeado". El resumen bajo la tabla ahora también nombra a Joplin, que la tabla ya mostraba con uso compartido cifrado.
- La guía de contribución, la plantilla de pull request y el formulario de errores ahora piden la entrada en el CHANGELOG, ya no en el README.
- Solo documentación: no cambió ningún código de la app en esta versión.

Un registro breve de lo que se corrigió o ajustó después de cada versión, para
quien necesita saber qué cambió sin leer los pull requests. Cada corrección tiene una
prueba que falla sin ella.

### v0.9.16: capturas de la fase 9

**Ajustes**

- Cuatro capturas nuevas en "La app en funcionamiento", hechas en la app real con la bóveda de demostración: la biblioteca de una carpeta, la ficha del artículo, la galería de portadas y el editor de plantilla. Cierran la fase 9 del plan. La bóveda de demostración ganó una carpeta Cardiología con seis artículos inventados, uno de cada tipo de estudio, dos con PDF, además de iconos y colores en las carpetas y una portada de color en la nota de clase.
- En la biblioteca, la columna del título ahora ocupa el espacio que sobra, y las demás columnas una fracción del ancho. Antes, en una ventana estrecha, el título quedaba apretado en pocas letras por línea. La tabla tiene un ancho mínimo y se desplaza de lado cuando la ventana es más estrecha.
- El filtro "Tipo de estudio" de la biblioteca quedó de la misma altura que los campos de al lado, con el nombre arriba, como los demás.
- En la galería de portadas, la plantilla elegida se marca con el color de selección de la app, el mismo de la nota abierta en la lista. Antes era un azul que no combinaba con el tema.

**Corregido (revisión local antes del PR)**

- Las plantillas "Científica con franja" y "Nota de color" cortaban un título largo: en la primera, la franja de color tenía altura fija y el título salía por debajo; en la segunda, el espacio sobre el título empujaba su final fuera de la página. Ahora la franja crece con el título, y el espacio sobre él es menor.
- Al pasar de un artículo a otro, la ficha del artículo se repetía: con cada cambio aparecía una fila "Ficha del artículo" más encima del texto. El error venía de la v0.9.7 y solo aparecía después de abrir varias notas seguidas.

### v0.9.15: portadas de nota en Quarkdown (fase 9, punto 6, primera parte)

**Ajustes**

- Cada nota puede tener una portada, dibujada por el motor de Quarkdown con sus propios datos. Un artículo importado ya recibe la portada científica (título, autores, revista, año, tipo de estudio y el color de la carpeta); una nota común no tiene portada hasta que eliges una.
- La lista de notas muestra la miniatura de la portada junto a cada nota. Solo la nota que cambió vuelve a dibujar su portada.
- El botón "Portada", en la barra de la nota, abre la galería: Predeterminada, Sin portada y cada plantilla ya dibujada con los datos de la propia nota. La app trae cuatro plantillas (científica, científica con franja, nota y nota de color).
- Puedes escribir tu propia plantilla en Quarkdown, con vista previa en vivo y los problemas mostrados por línea y columna. Los campos de la nota entran con `.read {titulo}`, `.read {autores}` y los demás que lista el editor. Las plantillas y la elección de cada nota quedan en la bóveda cifrada y llegan a tus otros dispositivos.
- Los datos de la nota entran como texto plano: un título con comandos o HTML se ve tal cual y nunca se ejecuta. La miniatura tampoco carga nada de fuera de la app, ni siquiera una imagen de una dirección que traiga una plantilla.
- Todavía no: la portada como primera página del PDF exportado (llega con la exportación de la fase 11), la imagen en la portada de nota común y el icono de la carpeta en la portada científica.
- Correcciones de la revisión, antes de abrir el PR: la plantilla científica no se dibujaba (la franja de color de arriba no tenía contenido y el motor la rechazaba); la miniatura ahora quita las direcciones externas en lugar de depender solo del bloqueo de la ventana; y, en el editor, la línea y la columna de un problema salían mal mientras seguías escribiendo antes de la siguiente vista previa.

### v0.9.14: plan de las fases 15, 16 y 17, para maestría, doctorado y artículos

**Ajustes**

- El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) ganó tres fases académicas, después de la fase 14. La fase 15 trae referencias y ABNT: citas en ABNT y en cualquier estilo CSL formateadas en el dispositivo, un verificador que señala una cita sin referencia y un campo que la norma exige, la lectura de la biblioteca del Zotero ya instalado, citar escribiendo el DOI o el PMID y el aviso de artículo retractado.
- La fase 16 cubre la lectura y la revisión de literatura: el resaltado en el PDF se vuelve nota con la cita y el enlace a la página, una matriz compara los estudios con el fragmento que sustenta cada celda, el cribado de revisión sistemática genera el diagrama PRISMA 2020, y los resaltados pueden volverse tarjetas de repaso espaciado.
- La fase 17 es la escritura: modo tesis ABNT con portada, portadilla, índice y listas, salida en PDF y DOCX, manuscrito en capítulos con metas de palabras y versiones, y comentarios y control de cambios del director, cifrados de extremo a extremo.
- El estilo ABNT disponible en CSL describe la norma de 2002, así que el plan prevé verificar cada tipo de referencia contra la NBR 6023:2018 y la NBR 10520:2023. Las bibliotecas nuevas (`hayagriva`, para las citas, PDF.js, para un lector de PDF dentro de la app, y `fsrs`, para el repaso espaciado) solo entran con aprobación.
- La sección "Próximos pasos" ahora cuenta dieciocho fases, de la 0 a la 17, en lugar de catorce.
- Corrección de la revisión de CodeRabbit en el PR #46: la tabla del inicio del plan ahora dice que la fase 16 depende de la fase 14 para abrir en el lector PDF de otras personas.
- Solo documentación: ningún código de la app cambió en esta versión.

### v0.9.13: búsqueda dentro de los PDF (fase 9, punto 4, segunda parte)

**Ajustes**

- Con la búsqueda por significado activada, la app lee el texto de cada PDF adjunto una sola vez, en segundo plano y después de las notas, y guarda en la bóveda cifrada los fragmentos con la página de cada uno. La ventana de la búsqueda por significado muestra cuántos PDF ya se leyeron.
- La barra de búsqueda encuentra una nota por lo que dice su PDF, por palabra o por significado, e indica en qué página ("en el PDF, p. 2"); cuando la nota se encontró por la palabra, esta aparece resaltada en el fragmento.
- En la tabla de la biblioteca, el filtro de palabras también busca en el texto de los PDF. Un artículo encontrado así muestra el fragmento y la página debajo del título; uno encontrado solo por significado dice "por significado". Los filtros de tipo de estudio y de años siguen aplicándose.
- Un PDF en la papelera, o borrado, sale de la búsqueda al instante; vuelve cuando se restaura su nota. Un PDF hecho solo de imágenes de texto (escaneado) no tiene nada que leer, y un archivo dañado se omite.
- Límites: hasta 500 páginas y 300 fragmentos por PDF. La búsqueda por palabra dentro de los PDF también depende del modelo, porque el texto entra en el índice al leer el PDF.
- Correcciones de la revisión, antes de abrir el PR: el límite de la búsqueda cuenta artículos, no fragmentos, así que los PDF que repiten una palabra común ya no ocultan a los demás; el filtro de la biblioteca sigue siendo exacto, y lo que solo tiene el mismo significado aparece cuando ningún artículo tiene las palabras; "COVID-19", "IL-6" y otras palabras con puntuación ahora se encuentran, también en las notas; y los corchetes de citas y enlaces ya no aparecen como resaltado.
- Correcciones de la revisión de CodeRabbit en el PR #45: una palabra con guion ("follow-up") encuentra el PDF donde se partió entre dos líneas; una palabra escrita con el acento como signo aparte encuentra la palabra acentuada, también en las notas.

### v0.9.12: vista de biblioteca (fase 9, punto 4, primera parte)

**Ajustes**

- En la lista de notas, "Ver como biblioteca" muestra los artículos de la carpeta elegida, y de las carpetas dentro de ella, en una tabla en lugar del editor: título, autores, año, revista, tipo de estudio y PDF. También funciona para las notas sin carpeta y para todas las notas. La columna de la carpeta aparece solo cuando los artículos vienen de más de una carpeta; las notas sin carpeta cuentan como un grupo.
- Haz clic en el nombre de cualquier columna, incluidas la carpeta y los PDF, para ordenar por ella, y otra vez para invertir. Los filtros buscan palabras en el título, los autores, la revista y el DOI (sin importar los acentos), por tipo de estudio y por intervalo de años. Al hacer clic en el título se abre el artículo.
- La búsqueda por significado dentro de los PDF llega en la próxima versión.
- Correcciones de la revisión, antes de abrir el PR: un artículo de una subcarpeta ahora se abre desde la tabla; editar una nota que no está en la lista ya no la agrega a ella; y el error de una carpeta ya no queda en pantalla mientras otra carga.
- Correcciones de la revisión de Kody y CodeRabbit en el PR #44: una lectura que termina después de cerrar la tabla se ignora; un DOI inválido ya no cuenta en el filtro; el número de PDF se actualiza cuando un PDF llega por sincronización o se agrega; y abrir desde el asistente la nota ya seleccionada cierra la tabla.

### v0.9.11: resumen estructurado del artículo (fase 9, punto 3)

**Ajustes**

- Debajo de la ficha del artículo, "Resumir desde el PDF" hace que el modelo del asistente lea el comienzo del PDF (hasta cuatro páginas, unos 8 mil caracteres) y arme un resumen con el esquema que pide el tipo de estudio: PICOT para ensayos, PECO para estudios observacionales, PIRD para diagnóstico, SPIDER para cualitativos, PCC para revisiones de alcance, y objetivo, método, resultados y conclusión para el resto. Si la ficha aún no tiene el tipo de estudio, el modelo lo clasifica antes y lo anota en la ficha; también puedes elegir el esquema.
- Cada campo muestra la página y el fragmento de donde salió. La app comprueba el fragmento en las páginas y, a su alrededor, los números (por su valor: 31,5 no se vuelve 3,15), al menos la mitad de las palabras y que el campo diga "no" donde el artículo lo dice; lo que no coincide queda como "no se encontró", nunca inventado.
- Cualquier campo se puede corregir, con saltos de línea. Una nueva lectura con el mismo esquema mantiene lo que corregiste, incluso una corrección hecha en otro dispositivo antes de sincronizar; cambiar de esquema empieza de cero, y la app pregunta antes de descartar tus correcciones.
- Correcciones de la revisión, antes de abrir el PR: un número con la coma en el lugar equivocado (3,15 en vez de 31,5) o un campo que dice lo contrario del artículo ya no pasan; resumir de nuevo sin elegir el esquema ya no cambia de esquema ni borra correcciones; una corrección hecha en otro dispositivo no se pierde; y una sincronización durante la lectura ya no descarta el resumen que llegó.

### v0.9.10: plan de la fase 14, defensa de los archivos subidos a la nube

**Ajustes**

- El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) ganó la fase 14, para una versión en la nube: un archivo subido no puede tomar el control del servidor, alcanzar la base de datos, los secretos o la red interna, modificar la plataforma ni servir para sacar datos de ella.
- La base es que el servidor nunca abre los archivos: llegan cifrados. El riesgo queda en el dispositivo de quien lo abre, donde un archivo con trampa que tome el dispositivo actúa con las claves y los permisos de esa cuenta, incluso en notas compartidas en las que es editora; el cifrado no lo impide. Por eso la fase reúne cuotas por cuenta, un contenedor sin privilegios y sin salida a internet, pruebas que intentan leer archivos de otra cuenta y, en el dispositivo de quien recibe, la lectura del PDF en un proceso aparte y aislado, la copia limpia y un antivirus local opcional.
- Solo documentación: ningún código de la app cambió en esta versión.

### v0.9.9: leer el artículo con tu propio GROBID (fase 9, parte H)

**Ajustes**

- Si ejecutas un servidor GROBID, indica la dirección en "Servidor GROBID (opcional)" al abrir la ficha del artículo. Así, "Leer con GROBID" lee las dos primeras páginas del PDF y rellena solo los campos vacíos de la ficha.
- Solo se envía una copia de esas dos páginas, sin tus anotaciones ni los metadatos del archivo, y a GROBID se le indica que no consulte Crossref por su cuenta. Un servidor en este ordenador no necesita pregunta; uno en otra máquina solo recibe las páginas después de que confirmes, en cada lectura, y solo por https.
- Lo que devuelve GROBID pasa por el mismo filtro que el modelo: solo queda lo que las páginas traen impreso, y el DOI entra solo después de que lo revises. La dirección del servidor queda solo en este dispositivo.
- Correcciones de la revisión: la copia ya no lleva nada dibujado solo en las páginas que quedan fuera (ni por recursos compartidos ni por glifos de fuentes Type 3), quita archivos asociados, XMP y datos privados de cualquier objeto, y conserva los perfiles de color que necesitan las páginas enviadas. Cuando no se puede saber qué llevaría la copia, no se hace y no se envía nada.

### v0.9.8: buscar el DOI en Crossref o en OpenAlex, con tu permiso (fase 9, parte G)

**Ajustes**

- Con un DOI en la ficha del artículo, "Buscar en internet" busca el artículo en Crossref o en OpenAlex y rellena solo los campos vacíos, ahora también volumen, número, páginas y editorial.
- Antes de cada búsqueda la ficha pregunta: muestra el DOI que va a salir, avisa de que el servicio sabrá qué artículo estás leyendo y te deja elegir el servicio. Solo se envía el DOI, sin correo ni otro dato de la nota, y la pregunta vuelve cada vez.
- Si el DOI de la ficha cambia entre la pregunta y el clic, no se envía nada. Una respuesta sobre otro DOI se descarta, y cada fallo (sin internet, DOI desconocido, el servicio pidiendo una pausa) se explica sin tocar la ficha.
- Correcciones de la revisión: el DOI se comprueba de nuevo justo antes de guardar, cerrar el panel durante la búsqueda ya no deja la nota desactualizada en la lista, las redirecciones comparten un solo límite de tiempo, y los títulos con "&#x03B2;" o "x<y" se ven bien.

### v0.9.7: la ficha del artículo rellenada desde el PDF (fase 9, parte F)

**Ajustes**

- Una nota de artículo con PDF muestra, encima del texto, la "Ficha del artículo": título, autores, revista, año, DOI y tipo de estudio. "Rellenar desde el PDF" hace que el modelo del asistente lea las dos primeras páginas y rellene los campos vacíos.
- El modelo no inventa: solo se queda lo que las páginas traen impreso, y la ventana dice qué quedó fuera por eso. El DOI que encuentra el modelo solo entra en la ficha después de que lo compruebes, porque puede ser el de un artículo citado. Lo que la ficha ya tiene nunca se cambia, y el texto de la nota solo se reescribe si aún no lo has tocado.
- Con la nube activada, esas dos páginas van al modelo de la nube, y el botón lo avisa antes.
- El DOI impreso en el PDF, que aparece al añadir el archivo, ahora va a la ficha con "Añadir a la ficha", después de que compruebes que es del artículo.
- Un DOI que no parece un DOI (como "pendiente") cuenta como vacío y se puede rellenar; y mandar la nota a la papelera mientras el modelo lee no guarda nada en ella.

### v0.9.6: los PDF en tus otros dispositivos (fase 9, parte E)

**Ajustes**

- Un PDF adjunto a una nota ahora aparece en los otros dispositivos de tu cuenta, entero y comprobado, y quitarlo en un dispositivo lo quita en los demás. Los PDF guardados antes de esta versión también viajan.
- El servidor nunca ve el contenido del archivo ni su huella: cada PDF viaja en trozos cifrados, con un nombre aleatorio, y la huella usa una clave que solo tienen tus dispositivos, así que nadie puede comparar tu archivo con una copia conocida por ella. El servidor sí ve cuántos trozos son, el tamaño de cada uno y cuándo suben; un PDF de tamaño muy particular podría reconocerse por eso.
- Un archivo que llega distinto de como salió se descarta y ves un aviso; el mismo PDF guardado en los dos dispositivos no se descarga otra vez.
- Los PDF de una nota compartida todavía no llegan a quienes la recibieron.

**Bugs**

- El servidor podía cortar la conexión siempre en el mismo punto cuando un dispositivo tenía que recibir muchas actualizaciones grandes de una vez: todo iba en un solo mensaje, mayor que el límite. Ahora va en varios mensajes que caben en el límite.

### v0.9.5: DOI del texto y límite de memoria del lector de PDF (fase 9, parte D)

**Bugs**

- Un PDF cuyas primeras páginas traían solo el DOI de un artículo citado podía rechazarse como repetido, si la bóveda ya tenía el PDF del citado, o quedarse con el DOI equivocado y bloquear después los PDF del citado. Ahora el DOI impreso en el texto nunca se toma como el del artículo: solo el DOI de los datos del PDF reconoce el artículo y se guarda. El impreso aparece en el mensaje, para que lo compruebes y lo agregues a la ficha si es del artículo, pero solo cuando los datos del PDF no traen DOI y las primeras páginas imprimen un único DOI; cuando el PDF ya estaba en la bóveda, no aparece.
- Un PDF armado a propósito podía hacer que el lector gastara memoria más allá del límite, guardando la longitud de muchos flujos dentro de flujos comprimidos. Ese camino ahora se mide antes de leer y solo recibe un límite propio, repartido entre esos flujos, cuando juntos pasarían de 64 MiB; un PDF común, aun con muchas longitudes guardadas aparte, se lee como antes, y la medición nunca tarda más que unas pocas pasadas por el archivo.
- Un texto con decenas de miles de DOI distintos se lee en una sola pasada, y la búsqueda en las primeras páginas termina la página donde encuentra el segundo DOI y no lee otra.

### v0.9.4: menos iconos, elegidos a mano (fase 9, parte C)

**Ajustes**

- La elección de icono de las carpetas ahora muestra una lista corta, elegida a mano y agrupada por tema (carpetas y archivos, marcas, personas, salud, estudio, trabajo, tecnología, arte, casa y viaje, naturaleza), en lugar de los cuatro conjuntos enteros. Son 664 iconos en lugar de unos 10 mil, y los dibujos de los iconos que lleva la app bajan de unos 5,5 MB a 0,6 MB.
- Una carpeta que usaba un icono que salió de la lista no se queda sin nada: muestra el icono de carpeta de siempre, con el color que elegiste.
- Una prueba comprueba que cada nombre de la lista existe de verdad en su conjunto, para que una errata no se convierta en un icono en blanco.

### v0.9.3: PDF de los artículos en la bóveda (fase 9, parte D)

**Ajustes**

- El menú de cada carpeta ganó "Agregar PDF…", y la barra de la nota ganó "Adjuntar PDF". La app lee el DOI y los datos del artículo dentro del propio PDF (los metadatos o, si faltan, el texto de las dos primeras páginas) y pone el archivo en la nota de referencia que la bóveda ya tiene para ese artículo, o crea una nota nueva con esos datos. El mismo archivo, o el mismo artículo, nunca se guarda dos veces: la app dice dónde ya está.
- Cada PDF queda cifrado en la bóveda con una clave propia, guardada envuelta por la clave maestra, en trozos de 1 MB que no pueden cambiarse de lugar ni cortarse sin que la app lo note. Al abrirlo, el archivo se verifica; un adjunto dañado se rechaza, nunca se entrega.
- La nota muestra sus PDF en una fila sobre el texto, con el tamaño, "Guardar copia en Descargas" y "Quitar" (con confirmación). El límite es de 100 MB por archivo, verificado antes de leer el archivo.
- Un PDF mal hecho u hostil no tumba la app: la lectura tiene límites de tamaño y cualquier fallo se vuelve "sin datos".
- Por ahora los PDF quedan solo en este dispositivo; llevarlos a los otros dispositivos de la bóveda es la próxima parte, sin que el servidor sepa qué archivo es.
- Correcciones de la revisión, antes de abrir el PR: la copia guardada siempre termina en ".pdf", aunque el nombre original fuera otro, y un nombre sin letras ni números pasa a "artigo.pdf"; una nota compartida solo para lectura no gana ni pierde PDF; un nombre de archivo mal codificado se rechaza en vez de leerse a medias; el nombre pierde las marcas invisibles que pueden hacer que un archivo parezca otro; y, cuando el PDF ya está en una nota que fue a la papelera, la app lo dice y "Abrir nota" lleva a la papelera.
- Correcciones de la revisión del PR: un PDF hecho de muchos trozos que se expanden mucho tiene un techo de memoria para el archivo entero, cifrado o no; un DOI hallado en el texto solo se usa cuando las primeras páginas traen uno solo, porque un segundo suele ser de un artículo citado; los títulos con "<" escrito como texto y los metadatos con comillas simples se leen bien; "Apellido, Nombre and Apellido, Nombre" pasa a dos autores; la lista de PDF bloquea todas las filas mientras uno se guarda o se quita y no avisa nada después de cerrada; si el PDF no pudo guardarse y la nota creada para él no fue a la papelera, la app dice qué nota quedó y ofrece abrirla; y un PDF dañado pide que se quite antes de adjuntarlo de nuevo.

### v0.9.2: iconos y colores en las carpetas (fase 9, parte C)

**Ajustes**

- El menú de cada carpeta tiene "Icono y color…". Hay unos 10 mil iconos de cuatro conjuntos abiertos (Tabler, Phosphor, Lucide y Healthicons, este hecho para la salud), que funcionan sin internet. Se buscan por el nombre del icono, en inglés ("heart", "book"), o por uno de 12 temas (salud, estudio, ciencia, trabajo y otros), y se pueden filtrar por conjunto.
- El color sale de una paleta de 11, con un tono para el tema claro y otro para el oscuro, todos comprobados en contraste con la barra lateral; o de un color libre, y la app avisa cuando casi no se ve en la barra. "Volver al predeterminado" quita los dos.
- El icono y el color se guardan con la carpeta y llegan a los otros dispositivos de la bóveda. Un dispositivo con una versión antigua de la app no los borra cuando cambia la carpeta.
- Los iconos se comprueban al compilar la app: solo entran formas de dibujo simples, nunca scripts, enlaces ni imágenes. Los créditos y las licencias de los conjuntos están en [`docs/AVISOS-DE-TERCEIROS.md`](docs/AVISOS-DE-TERCEIROS.md), y el texto de cada licencia va con los iconos dentro de la app.
- Correcciones de la revisión, antes de abrir el PR: si uno de los conjuntos de iconos no se abre, la ventana sigue avisando que los demás todavía están cargando; y un nombre de color que no es de la paleta nunca se toma por uno de sus colores.
- Corrección de la revisión del PR: cuando el registro que lleva las carpetas a los otros dispositivos no logra guardar un cambio (carpeta nueva, nombre, lugar, icono o color), el cambio se deshace también en este dispositivo. Antes, este dispositivo se quedaba con el cambio y los otros nunca lo recibían.
- Dos correcciones más de la revisión del PR: mientras el icono y el color se guardan, la elección queda bloqueada, para que lo guardado sea lo que muestra la ventana; y una carpeta cuyo conjunto de iconos no abrió a la primera muestra su icono en cuanto el conjunto abre, sin cerrar y abrir la barra lateral.

### v0.9.1: importar y exportar referencias (fase 9, parte B)

**Ajustes**

- El menú de cada carpeta tiene ahora "Importar referencias…" y "Exportar referencias…". Elija un archivo exportado de Zotero, Mendeley o EndNote (BibTeX, RIS o CSL-JSON) y cada artículo se convierte en una nota de la carpeta, con su ficha guardada aparte del texto; lo que ya está en la bóveda queda fuera y la app dice cuántos se omitieron. Para exportar, elija el formato y use "Copiar" o "Guardar en Descargas"; un archivo con el mismo nombre nunca se sobrescribe.
- Una importación acepta hasta 2000 referencias y 20 MB cada vez. Un archivo mayor se rechaza antes de leerlo, y un archivo guardado en una codificación distinta de UTF-8 se rechaza con el pedido de exportarlo de nuevo en UTF-8, para que los acentos no entren alterados.
- Correcciones de la revisión, antes de abrir el PR: un salto de línea en el título o en el resumen ya no crea un título falso ni una lista en la nota, y un punto en medio del título (".csv") no se lee como comando; si la importación falla a mitad, las notas que ya había creado van a la papelera; la clave de cita nueva no repite la de una referencia en la papelera; se lee un CSL-JSON guardado por el Bloc de notas de Windows; un nombre de archivo demasiado largo o reservado en Windows (como "CON") se ajusta, y una escritura que falla no deja un archivo a medias.
- Corrección de la revisión del PR: un "Copiar" que todavía esperaba al portapapeles cuando se cerró la ventana ya no muestra "Copiado" ni un error la próxima vez que se abre.
- Más correcciones de la revisión del PR: la clave de cita de un CSL-JSON es la que usa la exportación, y sigue siendo única en la bóveda; si alguna nota no puede ir a la papelera cuando la importación falla, el error dice cuántas quedaron; se reconoce un RIS con un encabezado largo antes del primer TY; un punto escapado (`\.csv`) aparece en el extracto de la nota; mientras "Copiar" espera, no cambian ni el formato ni "Guardar"; y "COM0", "COM¹", "LPT³" y "CONOUT$" también reciben un prefijo en el nombre del archivo.
- Tercera ronda de la revisión del PR: se reconoce un RIS con una línea de encabezado que parece una etiqueta ("UK - based database") antes del primer TY; un id que BibTeX no lee ("a 1") recibe una clave nueva que no repite la de otra carpeta; y, si alguna nota no puede ir a la papelera, el diálogo las enumera todas, cada una con un botón para abrirla; después de abrir una, las demás siguen en la lista del diálogo hasta que van a la papelera.

### v0.9.0: biblioteca de referencias (fase 9, parte A)

**Ajustes**

- Comienzo de la fase 9, la pestaña Científico: un módulo nuevo lee y escribe las referencias en los tres formatos que exportan Zotero, Mendeley y EndNote (BibTeX, RIS y CSL-JSON). Los acentos escritos al estilo de LaTeX (`{\'e}`) se convierten en letras normales, y los meses, editores, páginas y palabras clave pasan de un formato a otro sin perderse. Todavía no hay botón de importar en la interfaz; eso llega en las próximas partes.
- El mismo artículo no entra dos veces: la app reconoce el duplicado por el DOI o, sin DOI, por el título, el año y el primer autor; una referencia sin título ni DOI nunca se toma por otra. El DOI se encuentra en medio de un texto y se escribe siempre igual, venga como `https://doi.org/...`, `doi:` o solo el número.
- Cada referencia recibe una clave de cita con el patrón de los gestores (apellido, año y primera palabra del título, como `silva2024memoria`), con `a`, `b`, `c` al final cuando dos coinciden. Una clave que ya está en la lista nunca la toma una clave nueva.
- Ida y vuelta: CSL-JSON lo guarda todo, y BibTeX y RIS guardan lo que tienen campo para guardar; un tipo que no conocen sale como el más cercano (una nota de revista se vuelve artículo). En CSL-JSON quedan el tipo exacto (nota de periódico, entrada de enciclopedia, entrada de blog), las partículas y el sufijo de los nombres ("de Gaulle", "King Jr.") y la fecha tal como se escribió; en BibTeX quedan nota, edición, serie, capítulo, fecha de acceso, PMID, tesis de maestría, siglas en mayúsculas (`{DNA}`) y los párrafos del resumen; RIS acepta los archivos irregulares que exportan los sitios (encabezado suelto, `ER -`, varios ISSN, línea cortada). Un mes inválido nunca rompe la exportación, y un archivo con acentos anidados en exceso no congela la app.
- Una fecha que no es fecha ("en prensa") y el día de una fecha completa vuelven tal como estaban, en los tres formatos. RIS reconoce patente, software, mapa, video y otros tipos, une varias notas en una y ya no confunde una línea de resumen que empieza como "CT - guiada" con un campo. Las iniciales sin punto ("Silva, J R") ya no se leen como sufijo, y un `\{` suelto en un resumen no estropea el resto del archivo.
- Tercera revisión, antes de fusionar: una cadena de `@string` que se duplica en cada paso se detiene con un error en lugar de llenar la memoria; un `\{` en un nombre ya no une a dos autores; `day` completa una fecha que ya tiene mes, también en RIS; una tesis de maestría con tipo propio ("Dissertação") sigue siendo de maestría; la clave de cita del CSL pasa a ser la clave de BibTeX; una referencia con solo la clave ya no desaparece al exportar; la fecha de acceso escrita como texto vuelve; las palabras clave con `;` y `,` a la vez sobreviven, y una llave sin pareja ("alpha{; beta") ya no parte la palabra en dos en CSL-JSON, sin tocar las barras invertidas que escribió otro programa (`\\servidor\carpeta`); un DOI como "N/A" ya no une artículos distintos y `%2F` en un enlace ya no oculta el DOI; RIS lee `TY-JOUR` sin espacio, avisa cuando el archivo no tiene ningún registro, guarda la página cuando solo está la final, escribe la edición en una sola línea, devuelve "en prensa" en el año y marca la institución con coma en el nombre ("Johnson & Johnson, Inc.,") como hace EndNote; las opciones de cada nombre en CSL (orden fijo, coma antes del sufijo) quedan con el nombre correcto.
- Todo está escrito en Rust, sin ninguna dependencia nueva; la biblioteca de JavaScript que preveía el plan ya no hace falta.

### v0.8.0: umbral de apertura

**Ajustes**

- Fase 8 del plan: [`docs/PORTAO-DE-ABERTURA.md`](docs/PORTAO-DE-ABERTURA.md) (en portugués) dice, para cada criterio antes de abrir el proyecto, si ya se cumple, cuál es la prueba y qué falta. Hoy se cumplen 4 de 7: seguridad, idiomas, guía de la IA local y licencias. Faltan los 30 días de sync en la VPS, la medición en tres ordenadores y la decisión sobre la licencia de la app, que es del mantenedor.
- Nueva lista de licencias en [`docs/LICENCAS.md`](docs/LICENCAS.md): los modelos que la app descarga (Qwen3 con Apache-2.0; multilingual-e5-small, Whisper y Silero con MIT), los programas compilados en el instalador y todas las dependencias. La barrera de no regresión ahora falla si entra una dependencia con licencia copyleft fuerte, desconocida o sin licencia, si entra un modelo nuevo sin la licencia revisada, o si la lista queda desactualizada.
- `CONTRIBUTING.md` incluye el paso a paso de la IA local en modo de desarrollo: compilar llama-server, dónde quedan los modelos de una bóveda de prueba y cómo ejecutar las pruebas con los modelos reales, incluida la evaluación de las 50 preguntas sin red.

### v0.7.5: capturas de la fase 7

**Ajustes**

- Cuatro capturas nuevas en "La app en funcionamiento", hechas en la app real: pegar un diagrama de flujo en Mermaid, el diagrama en la pizarra, **Organizar** y el asistente de texto. Cierran la fase 7 del plan.
- El nombre de una pizarra en la lista de notas ahora sale de su texto más alto (el título), y no del último texto añadido. Antes, pegar un diagrama cambiaba el nombre de la pizarra por la etiqueta de una flecha. Las pizarras guardadas antes de esta versión reciben el nombre correcto (y la búsqueda correcta) una vez, al abrir la bóveda, sin cambiar de lugar en la lista.
- Un diagrama nuevo ya no cae encima de lo que ya está dibujado: si el centro de la pantalla está ocupado, entra justo debajo, alineado a la izquierda, y la vista va hasta él.
- En un diagrama Mermaid, una flecha que vuelve a un paso anterior (como "ajustar" de Revisar a Rascunho) rodea las cajas por fuera, y cada etiqueta queda al lado de su flecha, sin ninguna línea encima. Vale también para la flecha con etiqueta que crea **Organizar**. Con varias flechas que vuelven por los mismos pasos, cada carril nuevo pasa por fuera de la etiqueta del anterior, y una etiqueta demasiado larga para caber entre las líneas se divide en dos o tres líneas.
- El contorno azul que marca el botón con el foco, en las opciones lado a lado (como Resumir / Lista de tareas / Escribir un fragmento), aparecía recortado en una astilla; ahora queda entero, por dentro del borde redondeado.

### v0.7.4: la nube con tu propia clave, solo si la enciendes

**Ajustes**

- Fase 7 del plan, última parte: en **Pregunta a tus notas → Modelos** hay una sección nueva, **Nube, con tu propia clave**. Pegas una clave de la API de Anthropic y, si quieres, enciendes **Responder desde la nube**. Entonces las preguntas, la traducción, el diagrama, el asistente de texto y el **Organizar** de la pizarra los responde el modelo `claude-opus-5-5` en la nube, cobrado en tu cuenta de Anthropic. Sin clave, o con la clave guardada y la nube apagada, todo sigue en tu equipo, como antes.
- Solo sale del equipo lo que cada función ya enviaba al modelo local: la pregunta y los fragmentos de las notas elegidos para ella, el texto a traducir o reescribir, la lista de formas de la pizarra. Va por una conexión cifrada (HTTPS), directo a Anthropic, sin nombre de cuenta ni otras notas. La búsqueda por significado sigue en el dispositivo.
- La clave se guarda cifrada en la bóveda de este dispositivo, como la clave de sincronización: desaparece con la contraseña de la bóveda y no pasa a tus otros dispositivos. La ventana nunca la vuelve a leer, y **Olvidar la clave** la borra y apaga la nube de una vez. Una clave pegada con espacios o un salto de línea se acepta; lo que no empieza con `sk-ant-` se rechaza al momento, y la clave anterior se queda.
- Cuando Anthropic dice que no, la ventana explica por qué: clave rechazada, cuenta sin saldo, clave sin permiso, demasiadas solicitudes, servicio ocupado, sin conexión o el modelo prefirió no responder. Una respuesta cortada a mitad de camino cuenta como fallo, no como respuesta.
- Las solicitudes van con el recurso de respaldo de Anthropic encendido: si el modelo principal rechaza una solicitud por las reglas de seguridad de Anthropic, otro modelo suyo puede responder en su lugar, en la misma cuenta.
- Ninguna dependencia nueva: la nube usa el mismo cliente HTTP que ya descargaba los modelos. Las pruebas hablan con un servidor falso en el propio equipo; nada llega a Anthropic mientras corren.
- El plan de la fase 13 ahora dice claramente que un enlace corto cifrado solo oculta el destino al servidor si este entrega sin cambios la página que abre el enlace; la elección de la defensa (página con hash verificado, abrirlo en la propia app u otra) queda para el PR del acortador. La sección del plan en el README también cuenta catorce fases, de la 0 a la 13, en lugar de once.
- El panel de la nube ya no vuelve a un estado antiguo cuando una lectura atrasada llega después de un cambio más nuevo (por ejemplo, mostrar la clave guardada justo después de pedir olvidarla), y no toca nada si la ventana se cierra en medio de un cambio.

### v0.7.3: plan de la fase 13, el día a día

**Ajustes**

- El [plan de madurez](docs/PLANO-DE-MATURIDADE.md) ganó la fase 13: pestañas de planificación del día (un planificador con la cuadrícula del día, tareas con repetición y proyectos, y un pomodoro ligado a las tareas) y dos herramientas pequeñas, un generador de códigos QR que funciona en el dispositivo y un acortador de enlaces que puede ir cifrado para que el servidor no sepa adónde lleva el enlace.
- La idea viene de OpenTodo, un gestor de tareas de código abierto bajo la licencia AGPL. Como Quark Notes es propietario, la regla es de sala limpia: aprovechamos solo qué funciones existen y cómo se usa cada una, escritas con palabras nuestras y hechas desde cero en Rust y en el Material 3 de la app, sin copiar ninguna línea de código, texto, icono ni pantalla.
- Solo documentación: no cambió ningún código de la app en esta versión.

### v0.7.2: organizar la pizarra con una petición

**Ajustes**

- Fase 7 del plan, tercera parte: el botón **Organizar** (el icono de mosaico en la barra de la pizarra infinita) recibe una petición en palabras, como "une la recogida con el análisis y alinea todo a la izquierda", y el mismo modelo Qwen3 de **Pregunta a tus notas**, en tu propio ordenador, la convierte en acciones: unir dos formas con una flecha (con o sin etiqueta), alinear formas por un borde o por el centro, espaciarlas por igual y añadir cajas, elipses o rombos.
- La petición vale para las formas seleccionadas o, sin selección, para todas; la ventana dice cuál de las dos. Flechas, líneas, trazos libres y formas bloqueadas quedan fuera, y una caja con su etiqueta cuenta como una sola forma.
- El modelo no toca la pizarra. Solo ve una lista numerada de las formas (el tipo y las palabras de cada una) y escribe unas pocas líneas de acciones; la propia pizarra comprueba cada línea contra esa lista antes de que nada cambie. Si una línea no sirve, la app vuelve a pedir una vez, con el motivo; si la segunda tampoco sirve, la ventana dice que el modelo no logró convertir la petición en acciones, y nada cambia.
- Todo entra en un solo paso: un Ctrl+Z deshace todas las acciones, y el cambio queda en el historial y se sincroniza cifrado como cualquier edición. Las flechas se trazan al final, sobre las formas ya en su nuevo lugar. Si una forma de la lista desaparece o se bloquea mientras el modelo piensa (por ejemplo, por una edición de otra persona), no se aplica nada y la ventana pide intentarlo de nuevo.
- El modelo sigue haciendo una cosa a la vez, y **Parar** interrumpe la petición; lo que llegue después de Parar se descarta.
- La revisión local antes del envío corrigió dos puntos: tres frases de la ventana tenían nombres que la biblioteca de traducciones leería como plural; y una selección hecha solo de flechas mostraba "vale para las 0 formas seleccionadas", en vez de decir que nada de eso se puede organizar.
- La revisión del PR corrigió algunos puntos más antes de fusionar. Una respuesta del modelo cortada por longitud ya no se usa a medias: la app vuelve a pedir. Una acción mal escrita al final de la respuesta ya no desaparece en silencio; se rechaza la respuesta entera. El texto escrito con doble clic en una caja ahora queda unido a ella (se mueven juntos y cuentan como una forma). Si una forma de la lista gana o pierde un elemento mientras el modelo piensa, no se aplica nada. Distribuir formas demasiado anchas para el espacio las pone una junto a otra en vez de superponerlas, las flechas entre formas muy cercanas ya no salen al revés, y las formas que no se movieron no se vuelven a grabar en el historial.
- La segunda tanda de la revisión del PR corrigió dos puntos más. Una línea de acción mal escrita con un punto o una exclamación al final (como `MOVE 2.`), o corta con una palabra después del número (como `move 2 right`), también hace que se rechace la respuesta, en lugar de desaparecer. Y una respuesta del modelo que llega justo después de cerrar la bóveda se descarta, en lugar de entrar en la pizarra.

### v0.7.1: asistente de texto en el editor

**Ajustes**

- Fase 7 del plan, segunda parte: el botón **Asistente** (la varita en la barra del editor de texto) usa tres herramientas del mismo modelo Qwen3 de **Pregunta a tus notas**, en tu propia computadora: **Resumir** la nota en pocos puntos, armar una **Lista de tareas** con las acciones que pide y **Escribir un fragmento** a partir de un pedido tuyo de hasta 400 caracteres.
- El modelo entrega un borrador, y nada cambia hasta que eliges adónde va. **Insertar en la nota** pone el texto después de la línea del cursor, separado por líneas en blanco y nunca dentro de un bloque de código o de fórmula; es una edición como cualquier otra, así que un Ctrl+Z lo quita todo y el cambio se sincroniza cifrado. **Nota nueva** crea una nota en la misma carpeta, con un título que dice de dónde vino y una última línea que avisa que la escribió el modelo local; la original queda como está.
- El borrador pasa por una revisión antes de aparecer: la lista de tareas guarda solo las líneas de lista, todas con el formato `- [ ] tarea`, sin repetidas y con un máximo de 20; un resumen o fragmento sin palabras se pide de nuevo una vez, con el motivo; un bloque de código o de fórmula que el modelo dejó abierto se cierra, para que no se trague el resto de la nota. Si la nota no pide ninguna acción, la ventana lo dice en lugar de inventar tareas.
- En una nota que solo puedes leer (compartida contigo como lector), el borrador puede volverse nota nueva, pero no entra en la nota.
- El modelo sigue haciendo una cosa a la vez, y **Detener** interrumpe el borrador; lo que llegue después de Detener se descarta.
- La revisión local antes del envío corrigió cuatro puntos: un borrador que el modelo no terminó por falta de espacio pierde la última línea, que podía estar a medias; el texto de la nota ya no puede hacerse pasar por tu petición; el borrador nunca entra en medio de una tabla, una cita, un elemento de lista o un bloque abierto dentro de ellos; y una nota en la papelera no recibe borrador.
- La revisión automática del PR encontró un punto más, corregido antes de fusionar: un clic en **Asistente** o **Traducir nota** hecho mientras la última edición aún iba a la bóveda actuaba sobre otra nota si cambiabas de nota en ese instante. Ahora ese clic se descarta.

### v0.7.0: un diagrama en la pizarra a partir de una nota

**Ajustes**

- Fase 7 del plan, primera parte: el botón **Diagrama** (el icono de árbol en la barra de la pizarra infinita) pone un diagrama de flujo en la pizarra como formas, flechas y textos comunes. Después cada pieza se mueve, cambia de color y se borra como cualquier dibujo hecho a mano.
- El diagrama viene de una nota de texto, esbozado por el mismo modelo Qwen3 de **Pregunta a tus notas**, en tu propio ordenador, o de un texto Mermaid pegado (`flowchart` o `graph`), que funciona sin ningún modelo.
- El modelo no dibuja. Escribe unas pocas líneas de Mermaid, y el lector de la propia pizarra las revisa antes de que entre ninguna forma. Si la respuesta no sirve, la app pide otra vez, una sola, diciendo el motivo. Si la segunda tampoco sirve, la ventana lo dice y no añade nada a la pizarra, en lugar de inventar un dibujo.
- El diagrama entero entra en un solo paso: un Ctrl+Z lo quita todo. Las formas entran por el mismo camino que cualquier edición, así que quedan en el historial y se sincronizan cifradas. La nota de origen no cambia.
- El lector rechaza, con la línea del problema cuando la hay, un texto que no es un diagrama de flujo, una línea que no entiende, una etiqueta demasiado larga y un diagrama demasiado grande para leerse (más de 60 cajas o 120 flechas).
- De una nota larga solo se lee el comienzo (6000 caracteres), y el aviso del final lo dice.
- El modelo sigue haciendo una cosa a la vez: mientras dibuja, una pregunta o una traducción se rechaza con el motivo, y al revés también. **Parar** interrumpe el esbozo, y salir de la pizarra a mitad también lo detiene.
- Antes del envío, una revisión local corrigió ocho puntos: una flecha que vuelve atrás (como el "no" del ejemplo) o que salta filas ahora rodea las cajas por el costado, en lugar de cruzar otra caja o quedar encima de la flecha de ida; `--texto-->` sin espacios se lee como etiqueta; el texto pegado dentro de una cerca ```mermaid o con un bloque `---` de configuración arriba se acepta; una caja con etiqueta vacía muestra su propio nombre; un `end` de más se señala como error; **Detener** pulsado justo después de **Dibujar**, o cuando el modelo ya había terminado, ya no pone el diagrama en el tablero; un tablero ocupado con otra edición lo dice y guarda el texto; y el modelo tiene el doble de espacio para responder, para que un diagrama más grande no salga cortado.
- La revisión automática del pull request encontró más puntos, todos corregidos antes de fusionar: el espacio mayor de respuesta del modelo no llegaba al servidor en la app (solo en las pruebas); un **Parar** guardado para un esbozo se perdía cuando otro trabajo pasaba antes; tres comillas invertidas dentro de una etiqueta cortaban el bloque; una cerca de cuatro comillas invertidas o de virgulillas solo cierra con la misma marca; un subgrafo sin `end` (respuesta cortada a la mitad) se rechaza con la línea donde se abrió; una flecha a un subgrafo se rechaza, en vez de convertirse en una caja suelta con su nombre; el `;` dentro de una etiqueta de bandera (`A>sí; no]`) se queda en la etiqueta; una caja sin etiqueta cuyo nombre pasa de 120 caracteres se rechaza; dos flechas iguales entre cajas vecinas, o dos bucles en la misma caja, ya no quedan una sobre otra; un diagrama demasiado grande incluso para el zoom mínimo se abre por el principio, no por el medio; una forma abandonada con Esc a mitad del trazo se deshace al instante y no entra en el Ctrl+Z del diagrama; y el aviso de nota cortada se mantiene cuando el diagrama entra en el segundo intento.
- Límites conocidos: solo diagramas de flujo, no los otros tipos de Mermaid (secuencia, clases, gráficos); los marcos de subgrafo y los estilos se ignoran, y una flecha a un subgrafo se rechaza; la disposición es por capas, en la dirección que pide el texto.

### v0.6.3: correcciones de la revisión de la traducción

**Errores**

- Un bloque de código abierto justo después de la marca de un elemento de lista (`- ~~~rust`) no se reconocía: el código iba al modelo, el cierre se leía como apertura y el texto después del bloque quedaba sin traducir. Ahora el bloque pertenece al elemento y termina con él.
- Una marca que el modelo escribía de otra forma (`⟦01⟧` en lugar de `⟦1⟧`) pasaba la comprobación y podía dar la vuelta a un enlace. Ahora solo vale la marca exacta.
- Una respuesta solo con las partes protegidas, sin ninguna palabra, se aceptaba y el texto de la línea desaparecía. Ahora se rechaza, se pide de nuevo y, si hace falta, la línea queda en el original y entra en la cuenta del aviso.
- En una tabla, el modelo podía llevar el código de una celda a otra manteniendo las barras en su sitio. Ahora cada celda tiene que volver con sus propias partes protegidas; los espacios y las palabras dentro de ella pueden cambiar.
- Una línea con decenas de miles de `[` sin `]` hacía la traducción muy lenta (16 segundos para preparar una línea). Ahora se lee pocas veces.
- La prueba de la unión de los trozos en chino no probaba nada: el modelo de prueba devolvía el texto igual y la traducción volvía al original. Ahora cada trozo vuelve distinto y la prueba comprueba la unión exacta, sin espacio.
- Si cambiabas de carpeta mientras la lista se recargaba después de una traducción, la lista vieja podía tapar la carpeta nueva. Ahora la lista solo aparece si el lugar sigue siendo el mismo. Viniendo de una búsqueda, el aviso solo dice que abrió la nota nueva después de que cargó la lista de todas las notas.
- El botón **Parar** de la ventana de traducción podía, en un instante justo después del fin de la traducción, cancelar una pregunta nueva hecha en **Pregunta a tus notas**. Ahora solo detiene la traducción que empezó.

### v0.6.2: capturas de la fase 6

**Ajustes**

- Tres capturas nuevas en "La app en funcionamiento", hechas en la app real: la elección del idioma en la entrada, toda la app en chino simplificado y la ventana de traducir nota. Cierran la fase 6 del plan.

### v0.6.1: traducción de notas en el dispositivo

**Ajustes**

- Fase 6 del plan, segunda parte: el botón **Traducir nota** (el icono de traducción en la barra superior de una nota de texto) escribe la nota en portugués, inglés, español o chino simplificado con el mismo modelo Qwen3 de **Pregunta a tus notas**. Ningún motor nuevo, ninguna descarga extra, y nada sale de la computadora.
- La traducción entra como una nota nueva, en la misma carpeta, y su última línea dice de qué nota viene. La original queda como estaba.
- Se conserva el formato de Quarkdown: títulos, listas, tareas, citas y tablas mantienen sus marcas, y las fórmulas, el código, las llamadas a funciones (`.función {…}`) y las direcciones de los enlaces ni llegan al modelo, así que vuelven exactamente como eran.
- La app revisa cada respuesta del modelo antes de usarla. Si una línea vuelve sin alguna parte protegida, o con líneas de más o de menos, lo pide de nuevo y luego línea por línea. Una línea que vuelve igual, sin traducir, se pide otra vez sola, con el aviso de que no se tradujo. La línea que aun así no vuelva bien queda en el idioma original, y el aviso final dice cuántas fueron. Si ninguna línea sale bien, no se crea ninguna nota nueva.
- La ventana muestra el avance (parte 1 de 3, por ejemplo) y tiene el botón **Detener**. El modelo hace una cosa a la vez: un pedido hecho mientras traduce o responde se rechaza, no entra en una cola, y el mensaje dice por qué. Envíalo de nuevo cuando termine el trabajo o después de detenerlo.
- Si la ventana de traducción sale de la pantalla a mitad del trabajo, la traducción se detiene, porque ya nadie podría seguirla ni detenerla. Y si eliges otra nota mientras la lista se recarga con la traducción nueva, tu elección se mantiene.
- Correcciones de la revisión: las fórmulas en bloque `$$$` y las fórmulas con espacio (`$ x $`) también quedan fuera del texto enviado; un bloque de código dentro de una cita queda como está; un bloque en el margen termina el cuerpo de un elemento de lista; el modelo ya no puede perder los corchetes de un enlace, vaciarlo, ni pasar una marca o una barra de tabla de una línea a otra; una llamada entre llaves (`{.text …}`) queda entera; una línea que ya tiene los signos ⟦ ⟧ queda en el original y entra en la cuenta del aviso; una nota solo de código se rechaza antes de cargar el modelo; un bloque de código dejado abierto se cierra antes del pie; un **Detener** que llega después de la última respuesta, pero antes de guardar, no crea la nota; y lo que acabas de escribir se guarda antes de que empiece la traducción.
- La CI traduce una nota con todo tipo de formato usando el modelo real (Qwen3 1.7B), comprueba que nada protegido cambió y que el texto salió de verdad en inglés, en español y en chino.
- Corrección encontrada por la CI con el modelo real: con la instrucción en inglés para escribir en chino, Qwen3 1.7B devolvía casi toda la nota en portugués, sin traducir (7 de 9 líneas). Ahora la instrucción para el chino va escrita en chino, y la nota sale traducida; inglés y español siguen con la instrucción en inglés, que ya funcionaba. El modelo también quitaba el espacio junto a las barras de tabla (`|收缩压 |120 |`); ahora cada celda vuelve con los espacios que tenía. Y el aviso final dice que las líneas "quedaron igual que en el original", porque una palabra igual en las dos lenguas (como "Valor" en español) también vuelve igual.
- Correcciones de la revisión local, hecha antes de enviar a la CI: ```npm i``` al principio de la línea es código dentro del texto, no abre un bloque de código; una dirección con paréntesis (`…/Foo_(bar)`) queda entera; `+ [X]` cuenta como tarea hecha; `a<b e c>d` es texto, no una etiqueta HTML; una línea como `.NET es una plataforma` o `[Obs]: tomar el remedio` se traduce, porque solo una llamada sola en su línea o una referencia de enlace de verdad quedan como están; una nota sin título aparece en el pie como "Sin título" en el idioma nuevo; la ventana muestra "parte 1 de 3" desde el principio, y no "parte 0"; el aviso solo dice que abrió la nota nueva cuando la abrió, si no dice que está en la lista; una etiqueta con atributo sin valor, como `<details open>`, queda protegida; una llamada encadenada (`.sum {1} {2}::multiply {3}`) queda entera; una nota al pie (`[^nota]`) conserva su nombre y solo se traduce su texto; y, si guardar la nota nueva falla, la sincronización se entera igual.
- Límites conocidos: las notas de lienzo infinito no se traducen, solo las de texto. El vínculo con la original es por el nombre, en la última línea, porque la app todavía no tiene enlaces entre notas.

### v0.6.0: la app en cuatro idiomas

**Ajustes**

- Fase 6 del plan, primera parte: toda la interfaz existe en portugués, inglés, español y chino simplificado. El botón **Idioma**, arriba de la barra lateral y en la pantalla de la bóveda, cambia el idioma al instante, sin reiniciar, y la app recuerda la elección. La primera vez sigue el idioma del sistema, y usa inglés si el sistema está en un idioma que todavía no tiene.
- Fechas, números y plurales siguen el idioma elegido ("1 nota", "2 notas").
- Los mensajes que vienen del núcleo en Rust (errores de contraseña, de sincronización, de modelo y de micrófono) ahora salen como códigos, y la ventana los pone en palabras en el idioma de la interfaz. Así Rust no necesita conocer idiomas, y un idioma nuevo es solo un archivo de frases.
- Las frases viven en archivos JSON en el formato de i18next (`apps/desktop/src/i18n/locales`), que plataformas de traducción como Weblate leen sin conversión. El plan pedía la biblioteca `react-i18next`; quedó fuera, porque un módulo pequeño de la propia app hace lo mismo sin una dependencia nueva.
- Una verificación en la CI (`pnpm lint`) falla si una frase aparece en la interfaz sin clave, si un idioma tiene una clave menos que los otros o si Rust usa un código de mensaje sin frase.
- Límites conocidos: el detalle técnico de algunos errores internos (el texto de una biblioteca, por ejemplo) sigue en inglés dentro de la frase traducida. Weblate y las sugerencias de LibreTranslate quedan para la etapa de la VPS, al final del plan. La traducción de notas con el modelo local llegó en la v0.6.1.

**Correcciones antes de fusionar** (revisión del PR)

- La verificación de seguridad bloqueó el idioma guardado en el almacenamiento del navegador, que queda en texto plano en el disco. Ahora la elección la guarda el núcleo en Rust, en un archivo pequeño en la carpeta de la bóveda.
- Tras varias contraseñas incorrectas, el aviso de espera aparecía como un código (`errors:too_many_attempts_minutes`) en vez de la frase. El número de minutos iba como texto, y la ventana no podía elegir entre "1 minuto" y "2 minutos".
- Un error en la pantalla de la bóveda seguía en el idioma anterior al cambiar el idioma ahí mismo; ahora acompaña el cambio.
- "Recuerda que …" mostraba por un instante solo el dato, sin el "Lo recordaré:", hasta que terminaba de llegar la respuesta.
- Una descarga de modelo que fallaba por la conexión o el disco aparecía como "Error interno"; ahora dice que fue la conexión o el disco. Un rol de compartir desconocido muestra qué valor se rechazó.
- La verificación de traducciones también detecta textos en `label={abierto ? "Cerrar" : "Abrir"}`, en `{ label: "Guardar" }` y en más atributos, y revisa una por una las claves de las herramientas del tablero.
- La verificación de traducciones dejaba pasar una frase sin uso cuando solo empezaba igual que una clave armada (como `ask:model_…`); ahora la clave entera debe coincidir, inicio y final.
- La lista de notas creaba dos formateadores de fecha por nota en cada redibujado; ahora crea dos por idioma y los reutiliza.
- Si la lectura del idioma guardado se colgaba al abrir la app, la ventana quedaba en blanco; ahora abre en 0,3 s como máximo, y el idioma guardado se aplica cuando llega (salvo que ya hayas elegido otro).
- Dos cambios rápidos de idioma podían llegar al disco en desorden y dejar guardado el idioma equivocado; ahora cada elección lleva un número de orden que no depende del reloj, y la app solo graba una elección más nueva que la última grabada, de una en una, así que una grabación atrasada nunca queda encima de tu elección más reciente, y una grabación que falla a medias no deja un archivo a medio escribir.
- Trozos de la respuesta de una pregunta anterior que seguían llegando tras cerrar y reabrir la ventana de preguntas los tomaba la conversación nueva; ahora se descartan.

### v0.5.0: el asistente recuerda

**Ajustes**

- Fase 5 del plan: **Pergunte às notas** (Pregunta a tus notas) ahora es una conversación. Cerrar la app y abrirla de nuevo retoma la última conversación donde quedó, y una pregunta como "¿y el examen?" se entiende por lo que vino antes. **Nova conversa** (Nueva conversación) empieza otra, y **Conversas** (Conversaciones) lista las guardadas, con la opción de borrar.
- Escribe "Recuerda que prefiero respuestas cortas" y el asistente lo guarda sin llamar al modelo. En **Lembranças** (Recuerdos) puedes ver, añadir, editar y olvidar cada uno. Sigue los recuerdos como preferencias, pero nunca los cita como fuente: los hechos siguen saliendo solo de tus notas.
- Las conversaciones y los recuerdos viven en la bóveda, cifrados, y se sincronizan como cualquier nota, pero no aparecen en la lista de notas ni en la búsqueda, y no se pueden compartir.
- Olvidar es de verdad: el recuerdo sale de la base de datos (que sobrescribe el espacio borrado) y de tus otros dispositivos. Editar lo cambia por un recuerdo nuevo, para que la frase antigua no quede en el historial del nuevo.
- El plan pedía la biblioteca `rig-memory`; quedó fuera, porque la bóveda ya guarda, cifra y sincroniza, y una dependencia más solo repetiría eso.
- Límites conocidos: el servidor de Sync guarda las copias cifradas antiguas, que no puede leer, hasta que exista un "borrar en el servidor" (fase 10). El historial del manifiesto también guarda la clave del recuerdo antiguo, protegida por la clave de tu cuenta; así que quien tenga la clave de la cuenta y esas copias todavía puede leer la frase antigua. Las versiones antiguas de la app muestran conversaciones y recuerdos como notas de texto, así que actualiza todos los dispositivos.

**Correcciones antes de fusionar** (revisión del PR)

- Editar un recuerdo que fallaba a mitad borraba el original. Ahora el nuevo se graba primero y el antiguo sale solo después.
- Olvidar un recuerdo que fallaba al avisar a los otros dispositivos lo dejaba vivo en ellos y sin forma de reintentar aquí. Ahora el aviso va primero, y un fallo deja el recuerdo en su lugar para intentarlo otra vez.
- Un recuerdo o una conversación que un dispositivo con versión antigua sincronizó como nota vuelve a ser recuerdo o conversación al actualizar, y sale de la lista, de la búsqueda y del índice.
- Una pregunta nunca queda guardada sin su respuesta: las dos se graban juntas, y una respuesta demasiado larga se corta en el límite de la bóveda.
- "Recuerda que …" ya no graba en la bóveda abierta después de un bloqueo que llegó a mitad.
- **Conversas** y **Lembranças** se abren aunque no haya un modelo descargado, para leer y borrar lo que ya está guardado.
- Una conversación que terminaba de cargar después de **Nova conversa** ya no ocupa el lugar de la nueva. Al reabrir, una conversación borrada en otro dispositivo desaparece de la pantalla.
- En **Lembranças**, una lista leída antes de un cambio ya no oculta lo recién guardado, y un fallo al olvidar mantiene la pregunta abierta para intentarlo de nuevo.
- Sin modelo, una conversación guardada también se abre para leerla, y borrar el modelo elegido en la pantalla de modelos ya no oculta **Conversas** y **Lembranças**. Borrar una conversación mientras aún cargaba ya no la trae de vuelta.
- Una conversación que fallaba al guardar ya no muestra mensajes que no quedaron guardados. Un recuerdo que fallaba al olvidarse y se olvidaba en el segundo intento ahora también desaparece al reabrir la bóveda. Esto vale incluso cuando releer el estado guardado también falla la primera vez. Un recuerdo que una versión antigua guardó como nota vuelve a ser recuerdo al abrir la bóveda, sin esperar otro cambio. Una edición de recuerdo que ya había llegado a los otros dispositivos y fallaba al limpiar el antiguo ya no borra el nuevo. Una edición o conversación ya guardada ya no se informa como fallida cuando solo falla el orden interno posterior.
- Editar un recuerdo ahora cambia el antiguo por el nuevo de una vez: un fallo a mitad nunca deja los dos en la lista, y una copia antigua que sobre desaparece al reabrir la bóveda. Una nota nueva que no llegó a los otros dispositivos se deshace, sin quedarse solo en este. Dos dispositivos que conversan a la vez antes de sincronizar guardan los dos intercambios, cada pregunta junto a su respuesta.
- Si la conversación no se puede guardar, la respuesta y el recuerdo guardado siguen valiendo y la pantalla avisa que el intercambio no quedó en la conversación (antes, intentarlo de nuevo duplicaba el recuerdo). Una lista de conversaciones antigua ya no trae de vuelta una conversación borrada, una respuesta atrasada ya no cambia la conversación abierta, y una conversación borrada en otro dispositivo sale de la pantalla cuando la respuesta abre otra. En **Lembranças**, un cambio que falla igual muestra la lista.
- Una conversación nueva solo aparece en la lista (y llega a los otros dispositivos) después de que la pregunta y la respuesta quedan guardadas, así que un fallo nunca deja una conversación vacía, y una conversación ya guardada no se da por perdida solo porque releer la lista falló.
- Una pregunta como "Lembra que dia é a consulta?" va al modelo y ya no se guarda como recuerdo. Una respuesta que no se pudo guardar en la conversación sigue marcada así cuando sube al historial. Si guardar un cambio y releer el estado guardado fallan juntos, la pantalla sigue mostrando el estado anterior, y una edición que falló así ya no hace desaparecer el recuerdo.

### v0.4.3: capturas nuevas del README

**Ajustes**

- Las capturas de pantalla de este README se rehicieron con la nueva interfaz en Material Web.

**Errores**

Estos aparecieron mientras se hacían las capturas.

- La nota elegida en la lista quedaba en un azul fuerte, y la hora y el comienzo del texto apenas se leían sobre él. Ahora la fila elegida recibe un tono suave del color de la marca, con el texto en su color de siempre. Lo mismo vale para las opciones elegidas en grupos de botones y en las pestañas.
- El título "Quark Notes" de la barra lateral se partía en dos líneas, apretado por los botones de herramientas. Las herramientas ahora van en su propia línea, justo debajo del título.
- Con una nota larga abierta, el pie de la barra lateral, con "Sincronizado" y la Papelera, se salía por la parte de abajo de la ventana. Las tres columnas ahora quedan siempre dentro de la ventana, y solo la nota se desplaza.
- En Contactos y dispositivos, después de elegir Dispositivos, el marcador de la pestaña seguía en Contactos. Ahora acompaña a la pestaña abierta.
- El aviso de nota de solo lectura usaba el rojo de los errores. Ahora usa el índigo de los avisos informativos.

### v0.4.2: Material Web, parte 2

**Ajustes**

- Fase 12 del plan, terminada: MUI y Emotion salieron del proyecto. Los avisos cortos, las ayudas al pasar el ratón, las alertas y el contador de invitaciones ahora son componentes propios, dibujados con los colores y formas de Material 3, y el diseño de las pantallas usa CSS simple sobre esos mismos tokens.
- La app pesa un poco menos al descargarla: sumando JavaScript y CSS comprimidos, el paquete bajó de 517,9 kB a 510,4 kB.
- Las ayudas al pasar el ratón también aparecen cuando el foco llega con el teclado y se cierran con Esc; el aviso corto espera mientras el ratón o el foco están sobre él.

**Bugs**

- Dos pruebas simulaban el renderizado de la nota sin el campo de estilos que la app espera. En el CI, cuando la respuesta simulada llegaba antes del final de la prueba, la vista previa fallaba. Las pruebas ahora envían la respuesta completa.
- El nombre de un contacto ya no desaparece si se escribe justo cuando se abre la lista de contactos.
- El aviso en la parte inferior de la ventana ya no desaparece mientras el foco del teclado está en él, ni se queda abierto después de volver a mostrarse.
- Las pistas de los botones ahora también las leen los lectores de pantalla, como la explicación de "Compactar historial".

### v0.4.1: Material Web, parte 1

**Ajustes**

- Fase 12 del plan, primera parte: los botones, campos, ventanas, menús, listas, interruptores y pestañas de la app ahora son los componentes oficiales de Material 3 (Material Web), en lugar de los de MUI. Los colores claros y oscuros salen de las reglas de Material 3 y los iconos van incluidos en la app, sin descargar nada.
- Los avisos cortos, las ayudas al pasar el ratón y el diseño todavía usan MUI; cambian en la segunda parte, que también quita MUI del proyecto.

**Bugs**

- El lector de pantalla ahora anuncia las pestañas como pestañas, cuenta los elementos de las listas, llama al editor "Texto da nota" y al tablero de dibujo "Quadro". Antes, algunos de estos elementos no tenían nombre ni papel.
- El micrófono y las herramientas del tablero ya no parecen encendidos cuando la acción no ocurrió (por ejemplo, cuando aún no hay modelo de voz).
- Enter en un campo de una línea vuelve a enviar el formulario, como antes del cambio: desbloquear la bóveda, crearla, renombrar y cambiar la contraseña. Con el botón de enviar desactivado, Enter no hace nada, y Enter en el botón de mostrar la contraseña solo muestra la contraseña.
- Un interruptor, un selector, una pestaña o un filtro que la app rechaza vuelve al estado correcto al instante, en lugar de seguir mostrando la opción rechazada.
- El panel **Funções** pone el cursor en la búsqueda desde la primera vez que se abre, y elegir una función deja el cursor en el texto, no en el botón.
- Las carpetas con subcarpetas se abren y cierran con el teclado: flecha derecha abre, flecha izquierda cierra, y el lector de pantalla dice si la carpeta está abierta.

### v0.4.0: pregunta a tus notas

**Ajustes**

- Fase 4 del plan: el botón **Pergunte às notas** (Pregunta a tus notas), en la barra lateral, responde preguntas con lo que está en tus notas, y cada parte de la respuesta lleva un número, como [1], que abre la nota de donde salió. Cuando las notas no tienen la respuesta, lo dice en lugar de inventarla.
- Responde un modelo de lenguaje que corre en esta computadora (Qwen3, licencia Apache-2.0), mediante el llama-server de llama.cpp (MIT), que viene con la app. La primera vez, la ventana mide la memoria de la computadora, recomienda uno de tres modelos (Mínimo, Ligero y Completo, de 1,8 GB a 5 GB) y descarga el elegido desde un commit fijado, comprobando su SHA-256 antes de usarlo.
- El modelo nunca recorre la bóveda: la app elige antes hasta seis fragmentos (unos 3.000 tokens), uniendo la búsqueda por palabra y la búsqueda por sentido, y solo esos fragmentos llegan al modelo, junto con tus recuerdos y los últimos intercambios de la conversación abierta. Las notas en la papelera nunca entran, y una nota larga no ocupa más de tres lugares.
- El servidor del modelo no abre ningún puerto de red: atiende en un socket Unix, dentro de una carpeta nueva en cada ejecución que solo tu usuario puede abrir (0700). Antes de la primera pregunta, la app comprueba con el sistema operativo que quien atiende allí es el mismo proceso que ella inició, y toda llamada exige una contraseña nueva en cada ejecución, guardada solo en memoria (`zeroize`). Por ahora, por eso, la función corre en Linux y macOS. Arranca con la primera pregunta y se va tras 10 minutos sin uso, o en cuanto se cierra la bóveda, llevándose los fragmentos que aún tenía en memoria.
- La respuesta aparece mientras se escribe y se puede interrumpir con **Parar**. Debajo quedan los fragmentos leídos, cada uno con el enlace a su nota.
- Por ahora, el llama-server que viene con la app usa solo el procesador. La versión que usa la tarjeta gráfica (Vulkan) queda como descarga opcional para más adelante.
- CI nueva: un job compila llama-server, descarga el modelo Mínimo y hace 50 preguntas sobre 25 notas de ejemplo dentro de un espacio de red sin internet. Pasa si la nota correcta se cita en al menos el 80 % de ellas, lo que también muestra que nada tuvo que salir de la máquina.
- Correcciones de la revisión: la app comprueba que quien atiende en el socket Unix del servidor es su propio llama-server (debe repetir un nombre aleatorio dado al arrancar), y no otro programa en su lugar; cerrar la bóveda en medio de una respuesta la corta al instante; cerrar la ventana detiene la pregunta; una nota editada después de indexada no se cita con su texto viejo; una descarga que deja de enviar datos se rinde a los 60 segundos en vez de colgarse; un enlace como `[1](https://…)` no se vuelve cita; el modelo que no se pudo borrar del disco sigue elegido; y el archivo del modelo se comprueba por su SHA-256 antes de cargarlo.
- Los tres modelos quedaron fijados en un commit y un SHA-256, y la CI comprueba el archivo descargado. En la evaluación del 1 de diciembre de 2026, el modelo Mínimo citó la nota correcta en 47 de las 50 preguntas (94%).
- llama-server se compila con las instrucciones del procesador enumeradas una a una (AVX2, FMA, F16C, BMI2), y la app avisa antes de intentarlo cuando el procesador no las tiene, en vez de cerrarse con "instrucción ilegal".
- Segunda ronda de la revisión: una pregunta hecha en el instante en que la bóveda se bloquea ya no se ejecuta después de desbloquearla; la respuesta final que vuelve a la ventana trae solo los números de las citas (el texto y los fragmentos llegan por eventos, que el bloqueo corta); el archivo del modelo se verifica por SHA-256 antes de cada arranque del servidor; y bloquear la bóveda mata el proceso del modelo al instante, incluso a mitad de una respuesta. Bloquear mientras el modelo aún carga también mata el proceso. Cancelar una descarga ahora siempre gana, aunque llegue junto con un error, con el fin del archivo o en el último paso, y la lectura que quedó atrás termina sola en 60 segundos.
- Tercera ronda de la revisión: una marca de cita con una parte inválida, como `[0-3]` o `[1,3-2]`, queda como texto en la ventana entera, igual que lo que la app usa para la lista de fuentes; quitar un modelo mientras se elige otro ya no borra la nueva elección; el error de un arranque descartado (bóveda bloqueada, modelo cambiado) ya no queda pegado en la ventana; y el script que compila llama-server se niega a borrar una carpeta indicada por `LLAMA_SRC` fuera de la carpeta `target/`, para no llevarse el clon de alguien, ni siquiera a través de un enlace dentro de `target/`; y un número demasiado grande en una marca de cita ya no congela la ventana, y un número grande que la app todavía lee, pero que pasa de la última fuente, cae solo sin borrar el resto de la marca.
- Cuarta ronda de la revisión: quitar el modelo elegido pasó a ser un paso que se deshace (el archivo se aparta, se guarda la elección vacía y solo entonces se borra el archivo; si guardar falla, el archivo vuelve y la elección se queda; y si la app se cierra a mitad, el modelo vuelve a su lugar la próxima vez que se abre; si ni eso funciona, la ventana avisa y lo intenta de nuevo cada vez que se abre la pantalla); el aviso de "listo" sale en el mismo paso que instala el servidor, así que un bloqueo justo después no deja a la ventana creyendo que un servidor detenido está listo; una marca con espacios dentro, como `[ 1 ]`, se vuelve cita en la ventana como ya contaba la app, y una con signo, como `[+1]`, queda como texto en ambos lados; y Detener cierra la conexión con el servidor al instante, en lugar de dejarla abierta hasta la siguiente pregunta.
- Canal privado del servidor del modelo: antes escuchaba en un puerto de 127.0.0.1, y cualquier programa del ordenador, incluso de otro usuario, podía intentar ocupar ese puerto en su lugar o llamar a él. Ahora atiende en un socket Unix dentro de una carpeta 0700 creada en el momento, la app comprueba a través del sistema operativo, en cada conexión que lleva la contraseña o un fragmento, antes de enviar un solo byte, que al otro lado está el proceso que ella misma inició, y el servidor arranca con el entorno vacío, recibiendo solo el nombre; la contraseña llega por una tubería (pipe) que lee una vez al empezar, y no queda guardada donde otros programas leen. Es como cambiar una sala con número en la puerta, que cualquiera en el edificio puede buscar, por un cuarto cuya única llave está en tu bolsillo, y aun así mirar la cara de quien está dentro cada vez que se abre la puerta: si alguien cambia el archivo del socket después de que el servidor arrancó, la siguiente conexión encuentra al impostor y la app cuelga sin entregar la contraseña ni un pasaje. En Linux, la app también pide al sistema que ningún otro programa, ni siquiera de tu propio usuario, mire su memoria, donde vive la clave de la bóveda. Solo el sondeo del arranque, un `GET /health` fijo que no lleva nada secreto, va sin esa comprobación. Lo que queda fuera de la protección de la app es la memoria del propio servidor, que recibe la contraseña y los fragmentos y que la app no puede cerrar: otro programa tuyo puede mirarla donde el sistema deja que un programa inspeccione a otro (Ubuntu no lo deja, por defecto), y lo que un programa malicioso que corra como tú ya puede hacer de todos modos, como cambiar archivos o registrar teclas; eso ninguna app lo impide.
- Plan: entra la fase 12, el cambio de MUI por Material Web (los componentes oficiales de Material 3), después de esta fase.

### v0.3.1: voz local

**Ajustes**

- Fase 3 del plan: dictado y transcripción con Whisper funcionando en esta computadora. El botón de micrófono en la barra de la nota graba mientras hablas, y el texto de cada frase entra en el cursor en cuanto haces una pausa. El botón de al lado transcribe un archivo de audio (WAV, MP3, M4A, AAC, OGG o FLAC, hasta una hora) y pone el texto en la nota con la hora de cada tramo, como `[01:24] acordamos la entrega`.
- La ventana **Voz**, en la barra lateral, ofrece tres modelos (Ligero, Equilibrado y Preciso, de unos 60 MB a 570 MB) y el idioma del habla. Cada modelo se descarga una vez y se comprueba con el SHA-256 fijado en el código, y un detector de voz (Silero) evita que Whisper invente frases en el silencio. Las frases que Whisper suele inventar, como "Gracias por ver el video", se descartan cuando son todo lo que oyó, igual que sus notas de sonido, como "[Ruido de fondo]" o "(risas)".
- El sonido nunca va al disco: el micrófono y el archivo se leen en memoria, se convierten a 16 kHz y se borran (`zeroize`) en cuanto se vuelven texto. Guardar el audio dentro de la nota queda para cuando la app tenga adjuntos cifrados.
- En macOS, el sistema pide el permiso del micrófono con un aviso que explica este uso.
- La fase 11 entró en el [plan de madurez](docs/PLANO-DE-MATURIDADE.md#fase-11--modelos-tipos-de-nota-e-agentes-de-ia) (en portugués): plantillas de página (planner, storyboard, Cornell, kanban y otras), nuevos tipos de nota (código, tabla, Mermaid, mapa mental, panel), IA en la escritura y un servidor MCP con CLI para agentes como Cursor, Claude Code y Codex.
- La fase 10 (auditoría de la criptografía) incluye ahora la preparación poscuántica, según los principios de la [declaración 1 del CIRG](https://cirg.org/statements/1/): sobres de compartir híbridos X25519 + ML-KEM-1024, firmas Ed25519 + ML-DSA-87, un identificador de algoritmo en cada formato para cambiar de esquema por rotación de época, y una reserva de otra familia (SLH-DSA).
- Guía de diseño para quien trabaja en la app: la skill [Material 3 Expressive](.claude/skills/material-expressive-skill/SKILL.md) (licencia MIT) está en `.claude/skills/`. Claude Code la carga solo cuando el trabajo toca la interfaz, y orienta colores, tipografía, forma, movimiento, estados y accesibilidad. Como la app usa Material Web, entra por los tokens `--md-sys-*` ([origen y uso](.claude/skills/material-expressive-skill/ORIGEM.md), en portugués).
- Correcciones de la revisión: el texto dictado entra en un párrafo propio cuando el cursor está al final de un bloque, y no entra en una nota abierta solo para lectura (la app avisa en vez de perderlo); cerrar la nota durante el dictado detiene la grabación; un fallo en el último fragmento ya no borra lo que se había transcrito; cambiar de modelo dos veces seguidas ya no deja ganar a una carga vieja; una descarga interrumpida no deja un archivo a medias en el disco; y "música" o "risas" dictadas a propósito se quedan en el texto, solo la nota de sonido entre corchetes se descarta; y un archivo que solo tiene zumbido o silencio se rechaza en vez de convertirse en una frase inventada.
- El motor de voz (whisper.cpp) se compila ahora para una base de procesador portátil (AVX2) en vez de solo para la máquina que compila; antes, la app generada en una máquina más nueva podía cerrarse con "instrucción ilegal" en un ordenador más antiguo, como pasó en la CI.

### v0.3.0: búsqueda por sentido

**Ajustes**

- Fase 2 del plan: la búsqueda encuentra notas por su sentido, no solo por las palabras. "Hipertensión" encuentra la nota que habla de "presión alta". El botón **Busca por sentido**, arriba en la barra lateral, descarga el modelo una vez (multilingual-e5-small, licencia MIT, unos 490 MB), comprueba cada archivo con el SHA-256 fijado en el código y activa la búsqueda. Los resultados hallados solo por sentido llevan la etiqueta "por sentido".
- El modelo se ejecuta en este ordenador, en Rust puro (candle). Los fragmentos y los vectores quedan dentro del baúl SQLCipher, cifrados como las notas; una prueba comprueba que ni el texto ni los números aparecen legibles en el archivo.
- Las notas se indexan en segundo plano, por lotes, solo las que cambiaron. El baúl queda ocupado como mucho decenas de milisegundos cada vez (53 ms en la prueba con 10 000 notas), así que la interfaz no se congela. Una nota editada mientras se indexaba nunca recibe vectores viejos: vuelve a la cola.
- La barra de búsqueda une la lista por palabras y la lista por sentido con *reciprocal rank fusion*: una nota arriba en ambas sale primero, y una hallada solo por sentido también aparece.
- Cambio respecto al plan: en lugar de fastembed con ONNX y sqlite-vec, el modelo corre en candle y los vectores van en una tabla común, comparados uno a uno en Rust. El proyecto prohíbe código `unsafe` y extensiones en C cargadas en SQLite; comparar uno a uno es exacto y tarda pocos milisegundos al tamaño de un baúl personal. El adaptador de Rig pasa a la fase 4.
- CI nueva: un job descarga el modelo en la revisión fijada, comprueba los hashes y prueba la búsqueda por sinónimo con el modelo real.
- Plan: se suma la fase 10, una auditoría del cifrado de extremo a extremo después de la pestaña Científico, con una prueba que busca texto en claro en todo lo que sale del equipo y una pantalla que muestra lo que recibe el servidor.
- Correcciones de la revisión: la lista por sentido deja fuera las notas de la papelera antes de ordenar, así que una nota larga borrada ya no empuja fuera a una nota viva; borrar una nota para siempre también quita sus vectores de la memoria; un modelo que termina de cargar después de borrarse se descarta; si la preferencia no se puede guardar, la app lo avisa en lugar de decir que salió bien; y un error de descarga desaparece de la ventana cuando el nuevo intento funciona.

### v0.2.9: entorno de prueba y README en cuatro idiomas

**Ajustes**

- Fase 0 del plan: Dockerfile del servidor de sincronización y un compose con Postgres en `deploy/`, con los pasos para levantarlo en Dokploy en un VPS ([deploy/README.md](deploy/README.md), en portugués). El servidor y la base de datos arrancan sanos y las notas se guardan en Postgres.
- Fase 1 del plan: este README en [inglés](README.en.md), español y [chino](README.zh-CN.md), con una barra de idiomas arriba. El portugués sigue siendo la referencia.
- Fase 9 en el plan: la pestaña Científico, después de las fases de IA, con ficha y resumen estructurado de artículos por la IA local, iconos abiertos (MIT, ISC y CC0) y colores en las carpetas, y portadas hechas en Quarkdown.
- CI nueva: construye la imagen del servidor y levanta el compose en cada cambio del servidor, y avisa (sin fallar) cuando el README en portugués cambia y las traducciones se quedan atrás.

### v0.2.8: plan de madurez

**Ajustes**

- Nuevo [plan de madurez](docs/PLANO-DE-MATURIDADE.md) (en portugués): el camino en nueve fases hasta que la app esté lista para abrirse, con entorno de pruebas en una VPS, README en inglés, español y chino, búsqueda semántica, voz local con Whisper, preguntas a las notas, memoria del agente, app en cuatro idiomas y una barrera de apertura.
- Dos diagramas nuevos: la arquitectura de la IA local (`docs/diagrams/ia-local.png`) y el mapa de las fases (`docs/diagrams/plano-maturidade.png`).
- Solo documentación: ningún código de la app cambió en esta versión.

### v0.2.7: vitrina del repositorio

**Ajustes**

- Badges en la parte superior del README: estado de la CI y de la verificación de seguridad, versión, licencias, conocimiento cero y las tecnologías principales, más una línea de atajos.
- Documentos estándar de GitHub: `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md` y `CHANGELOG.md`, presentados en la sección [Contribuir, seguridad y soporte](README.es.md#contribuir).
- Formularios de issue para bug y mejora (sin issue en blanco, con el camino del reporte privado de seguridad), plantilla de pull request con lista de verificación y `CODEOWNERS`.

### v0.2.6: la contraseña sigue funcionando después de una frase nueva

**Errores**

- Generar una frase de recuperación nueva hacía que la contraseña dejara de abrir la bóveda: la contraseña está atada a la versión del encabezado, y la frase nueva subía la versión sin volver a atar la contraseña. Ahora generar la frase pide la contraseña actual y la ata a la versión nueva. Una contraseña incorrecta se rechaza antes de grabar nada y cuenta para la misma espera de la puerta de entrada. Ningún botón de la app usaba todavía esa función, así que ninguna bóveda se vio afectada.

### v0.2.5: hallazgos antiguos de Semgrep y de la revisión automática

El primer escaneo completo en GitHub encontró dos puntos que ya estaban en `main` antes del plugin de seguridad, y la revisión automática de este PR encontró cuatro más en el código de la v0.2.3 y de la v0.2.4.

**Errores**

- La app buscaba el motor de Quarkdown en tres lugares, incluso en una variable de entorno y en una carpeta de desarrollo, aun en el build de producción. Ahora el build de producción solo usa el motor que el instalador pone junto a la app; los otros dos caminos quedan solo en el build de desarrollo.
- El ejemplo que genera la bóveda de las capturas lee la carpeta de salida desde la línea de comandos. Es un uso legítimo, sin decisión de seguridad; quedó marcado con el motivo, para que Semgrep no lo vuelva a señalar.
- Detrás de un proxy, el servidor leía el primer campo del encabezado de dirección, que el propio cliente puede escribir. Así se podía cambiar de dirección en cada solicitud y escapar de los límites de inicio de sesión y de conexión. Ahora vale solo el último campo, el que agrega el proxy.
- Con la bóveda abierta en dos ventanas, la ventana abierta primero todavía aceptaba la contraseña antigua para cambiar de contraseña, y sobrescribía el cambio hecho en la otra. Ahora el cambio verifica la contraseña contra el encabezado que está en el disco y se construye sobre él.
- La barrera local pasaba como "sin parámetros de prueba" cuando `cargo tree` fallaba. Ahora la falla de `cargo tree` hace caer la barrera.
- La prueba de que las frases de recuperación incorrectas cuentan para la espera usaba una frase inválida, que ni siquiera llega a contar. Ahora usa una frase válida de otra bóveda y verifica que la espera empiece.

### v0.2.4: prueba de penetración y seguridad en GitHub

**Ajustes**

- Prueba de penetración de la criptografía y del servidor de sincronización: 32 pruebas de ataque (manipulación, repetición, regreso de un encabezado antiguo, degradación de Argon2, sobres y épocas falsificados, inicios de sesión repetidos, tramas hostiles), todas bloqueadas. Detalles en [Prueba de penetración](docs/SEGURANCA.es.md#prueba-de-penetración).
- Los tres escáneres ahora también se ejecutan en GitHub, en cada pull request, en `main` y cada lunes.
- La barrera verifica que el parámetro de prueba de Argon2 no entre en el build de la app ni en el del servidor.

**Errores**

- El escaneo del historial con TruffleHog fallaba cuando el repositorio era un worktree de git. Ahora monta la base común de git.

**Quedó para después**

- Ejecutar Semgrep y Trivy desde aquí: Docker Hub se negó a descargar las imágenes (límite de descargas). El primer escaneo completo sale por el workflow de GitHub.

### v0.2.3: plugin de seguridad y capturas del acceso

**Ajustes**

- Tres verificaciones de seguridad como hooks de git, cada una en un contenedor con versión fija: TruffleHog busca secretos en el commit, Semgrep busca código peligroso y Trivy busca dependencias con fallas conocidas en el push. Detalles en [Verificación de seguridad](docs/SEGURANCA.es.md#verificación-de-seguridad).
- README con capturas reales de las pantallas nuevas de acceso: contraseña débil, contraseña buena, cambio de contraseña y espera después de errores.

**Errores**

- El medidor de fuerza de la contraseña se subía encima de la pista cuando esta ocupaba tres líneas. Ahora queda justo debajo de la pista.
- El inicio de sesión de la v0.2.2 se había fusionado en la rama de las correcciones, y no en `main`. Este PR lo lleva a `main`.
- Una contraseña débil escrita con letras de ancho completo (como ｐａｓｓｗｏｒｄ) pasaba la puntuación de fuerza, pero se convertía en la contraseña común al abrir la bóveda. Ahora la puntuación se le da a la contraseña ya normalizada (NFKC), igual a la que deriva la clave.
- Si el reloj de la computadora retrocedía durante la espera, la espera volvía a empezar desde cero y podía durar más de lo debido. Ahora cuenta a partir de la nueva hora sin pasarse del tiempo restante.
- Dos intentos incorrectos al mismo tiempo podían contar como uno solo. Ahora entran en cola y todos cuentan.
- En el servidor, una avalancha de direcciones nuevas hacía que el limitador recorriera toda la tabla en cada conexión. Ahora la recorre como máximo una vez cada 10 segundos.
- Si la app no lograba evaluar la contraseña, la pantalla la daba por buena. Ahora muestra que no lo logró, mantiene el botón bloqueado y vuelve a intentarlo sola.
- La pantalla guardaba una copia de la contraseña después de borrar el campo. Ahora la descarta.

### v0.2.2: acceso robusto a la bóveda

**Ajustes**

- Contraseña nueva con al menos 12 caracteres y fuerza mínima 3 de 4 (zxcvbn), con un medidor en pantalla que usa la misma regla que Rust.
- Botón para mostrar y ocultar la contraseña, y autocompletado correcto (contraseña nueva o actual) para gestores de contraseñas.
- Después de 5 errores en la contraseña o en las 24 palabras, una espera que se duplica de 30 s a 15 min y sobrevive a reiniciar la app.
- Cambiar la contraseña desde el menú lateral, pidiendo la actual; las 24 palabras siguen siendo las mismas.
- En el servidor, límites por dirección para conexiones, inicios de sesión con firma falsa, cuentas nuevas y búsquedas de vínculo.

**Errores**

- Una advertencia de clippy en una prueba del núcleo rompía la barrera local.

### v0.2.1: correcciones de la revisión del PR #2

**En el dispositivo**

- Una revocación llegaba y se perdía si la nota estaba fuera de los objetivos activos. Ahora queda marcada de todos modos.
- Las ediciones que no podían salir (nota de solo lectura, atrapada detrás de una clave nueva, no seguida) ocupaban el lote y trababan las de otras notas. Ahora la cola se lee por páginas y solo cuenta lo que de verdad sale.
- Quitar a un miembro, generar la clave nueva y encolar la época se volvieron una sola operación: o ocurre todo, o nada.
- Aceptar una invitación graba la nota, la clave y el dueño juntos, en una transacción. Antes, una falla a la mitad dejaba una nota compartida sin dueño, que pasaba por nota tuya.
- Un nuevo intento de aceptar una invitación ahora rehace también la entrada de la nota en el índice, por si esa fue la parte que falló.
- La invitación y la respuesta se marcan juntas, al final de la aceptación.
- Una nota de solo lectura ya no acepta importación.
- Compartir o compactar que fallan devuelven las ediciones que habían reservado; compactar rechaza una nota inexistente.
- Las invitaciones antiguas (protocolo 1) vuelven a abrirse; el contexto de las nuevas sigue cubierto por la firma.

**En el servidor**

- El aviso de revocación pasa a escucharse antes de que el dispositivo se registre; si el canal se retrasa o se cierra, la sesión cae (falla cerrado).
- La comprobación de escritura y la grabación ocurren en el mismo turno del documento que `Grant` y `Revoke`, sin hueco para un cambio de rol en medio.
- El rechazo de una escritura se envía después de liberar ese turno. Antes, un cliente que no leía las respuestas podía retener el documento para todos.
- Al suscribirse a un documento, el canal en vivo y la lectura de acceso ocurren en el mismo turno del documento. Antes, revocar y devolver el acceso en ese intervalo podía cortar las actualizaciones en vivo.
- Los canales de invitaciones y de cuenta se suscriben con el mapa bloqueado, sin carrera con la limpieza periódica.

**Quedó para después, a propósito**

- El recorrido de las ediciones pendientes vuelve a empezar desde el inicio en cada ciclo. Solo estorba con más de 16 mil ediciones atascadas delante de una que puede salir; un cursor que dé la vuelta lo resolvería, a costa de enviar ediciones de una nota fuera de orden.

## Qué cambió en la v0.2

La v0.1 dejó una lista honesta de puntos "para después". Esta versión resuelve
casi todos:

| Punto de la v0.1 | Cómo quedó en la v0.2 |
|---|---|
| Quien era quitado de una nota seguía leyendo lo que venía después | Cambio de clave al dejar de compartir, con épocas firmadas por el dueño |
| Los contactos eran solo un código hexadecimal | Huella digital, verificación TOFU y **nombre elegido por ti** |
| Una invitación antigua podía volver a presentarse | Las invitaciones ya vistas quedan registradas (anti-replay) y el encabezado tiene generación anti-rollback |
| Todo uso compartido daba poder de edición | Roles de lector y editor, validados en el núcleo y en el servidor |
| El historial del CRDT solo crecía | Compactación del historial en el servidor, a partir de una base |
| Un dispositivo perdido seguía teniendo acceso | Lista de dispositivos y revocación firmada por la identidad de la cuenta |
| El servidor solo se probaba contra Postgres | La CI también prueba contra pgrust |
| Las contraseñas quedaban en la memoria | `zeroize` en contraseñas y claves derivadas |
| Deshacer en la pizarra fallaba tras un cambio remoto | Pila de deshacer que respeta los cambios de otros dispositivos |
| El botón de compartir desaparecía en ventanas estrechas | Botón fijo a la derecha de la barra y en la esquina de la pizarra; la barra se desplaza por dentro |
| La lista de notas mostraba marcado crudo (`.box`, líneas de tabla) | Resumen en texto limpio, sin código, fórmulas ni llamadas de bloque |
| El editor coloreaba como código los cuerpos de llamadas con sangría | Regla de bloque con sangría eliminada, como en el motor |
| La invitación seguía abierta después de responderla | El cuadro de invitaciones se cierra solo cuando no queda ninguna |

Quedaron para una próxima versión, a propósito:

- **OPAQUE.** No aplica aquí: el inicio de sesión entre dispositivos ya usa identidades Ed25519 y ninguna contraseña llega al servidor.
- **LISTEN/NOTIFY en el relay.** Solo hace falta con varios procesos de servidor; hoy basta un hub en memoria.
- **Rotación de la clave maestra.** Exige volver a cifrar toda la bóveda; entra junto con el cambio de contraseña.
- **Adjuntos cifrados.** Imágenes y PDF dentro de las notas, con clave por archivo.
- **Nombres de dispositivos.** Hoy la lista muestra el identificador; un nombre legible ("laptop del trabajo") es el siguiente paso natural.
