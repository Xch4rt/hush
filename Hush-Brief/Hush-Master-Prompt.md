# Hush · Your voice, anywhere

## Mandato para el agente de desarrollo

Actuá como ingeniero principal de escritorio, especialista en Rust, audio y diseño de interacción. Construí Hush, una aplicación de dictado open source para macOS, desde el repositorio actual hasta una versión instalable y verificable. El primer usuario trabaja en una Mac Apple Silicon, habla español de Nicaragua, mezcla términos técnicos en inglés y dicta instrucciones largas a Codex y Claude Code desde la terminal. Diseñá para ese uso diario. Dejá preparado el núcleo para Windows.

Leé este documento completo y mirá Hush-Referencia.png si está disponible. El único diseño elegido es **04 Dictado**, abajo a la derecha. El resto son alternativas descartadas. La especificación escrita permite trabajar sin la imagen. Si hay conflicto, conservá la apariencia de 04 y priorizá el comportamiento seguro definido aquí.

Inspeccioná el estado de Git, instrucciones del proyecto, herramientas, plataforma y código previo. Preservá cambios ajenos. Si el directorio está vacío, inicializá el proyecto. Si contiene otros proyectos, usá una subcarpeta hush. Escribí un plan corto con criterios de aceptación y empezá a implementar en el mismo turno. Continuá hasta agotar el trabajo ejecutable. No te detengás al completar la maqueta. Mantené un registro breve en docs/status.md con pruebas reales, decisiones, bloqueos y siguiente acción, para retomar entre sesiones. Si falta una credencial o un equipo, seguí con todo lo independiente. No publiques, compres certificados ni subas contenido a terceros sin autorización explícita.

## 1 · Contrato de producto

Hush vive en la barra de menú. Al terminar la configuración inicial, el Dock y el escritorio quedan libres. El micrófono permanece cerrado en reposo. El usuario coloca el cursor, activa el atajo, suelta las teclas, habla, ve texto parcial y finaliza con otro atajo. El texto final entra una sola vez en el campo original. Sin cuentas, suscripciones, telemetría ni servicios remotos para dictar. La descarga inicial de modelos es explícita. Debe funcionar con la red apagada después de instalar el modelo.

Ejemplo de punta a punta. En un prompt de Codex ya está escrito «En Bookeame, ». El usuario dicta «revisá el middleware de autenticación y agregá un test para el refresh token». Hush muestra las últimas palabras mientras escucha. Al terminar, conserva el prefijo y agrega el dictado en el cursor. El usuario puede seguir editando. Nunca insertar hipótesis parciales.

Atajos iniciales configurables, sujetos a pruebas de conflictos y distribución de teclado.

| Acción | Teclas | Efecto |
|---|---|---|
| Iniciar | ⌥ Espacio | Capturar destino, abrir widget y empezar a escuchar. Ignorar repeticiones |
| Finalizar | ⌥ Return | Detener, finalizar transcripción e insertar sin enviar |
| Finalizar y enviar | ⌥ ⇧ Return | Solo en destinos verificados y autorizados expresamente |
| Pausar o reanudar | ⌥ P | Suspender captura y cronómetro, conservar el borrador |
| Cancelar | Esc | Descartar la sesión antes de insertar y cerrar |

Solo el inicio es global en reposo. Registrá los demás durante la sesión y liberarlos al terminar. Evitá que Esc o Return lleguen también a la app destino. Detectá conflictos, ofrecé reasignación y revertí cambios fallidos. No escuchar pulsaciones generales ni guardar teclas. El botón cuadrado equivale a finalizar sin enviar. El botón de pausa cambia a reanudar. El menú de barra permite iniciar, cancelar, abrir ajustes y salir.

## 2 · Dirección visual obligatoria

Reproducí el panel inferior derecho como interfaz funcional. La captura muestra un acercamiento. No dibujes la terminal, el fondo, el título «04 Dictado» ni la cuadrícula dentro de la app. Tampoco uses la imagen como fondo. Construí los elementos con controles accesibles, vectores y Canvas.

- Panel flotante horizontal de grafito ahumado, esquinas continuas y sombra difusa. Ancho inicial 384 pt, alto de una línea aproximadamente 108 pt, radio 25 pt, márgenes laterales 20 pt y verticales 14 pt. Ajustar tras comparar capturas. Mantener 16 pt como mínimo a cada lado en pantallas estrechas.
- Centro inferior del área visible del monitor donde empezó la sesión, 32 pt por encima del borde útil. Respetar Dock y cambios de pantalla. Crece hacia arriba sin mover la base. Si tapa el cursor y se conoce su posición, desplazar el panel lo mínimo. Permitir posición inferior, superior o personalizada por pantalla y restablecerla.
- Fondo inicial rgba(32,32,39,.86), desenfoque nativo cuando sea viable, borde interior blanco al 16% de 1 px, sombra negra al 28% con desplazamiento vertical de 10 pt y difusión de 28 pt. Alternativa opaca #24242B al reducir transparencia. Evitar doble sombra y esquinas negras.
- Fila superior de 36 pt. A la izquierda una onda de unos 106 × 28 pt con 24 barras verticales de 2.5–3 pt y extremos redondeados. Gradiente lavanda #A78BFA a orquídea #D68BFA. A continuación, tiempo 0:12 con números tabulares de 16 pt. Espacio flexible. A la derecha, dos botones circulares de 34 pt separados 10 pt, fondo blanco al 12%, iconos blancos de pausa y cuadrado de parada. Áreas interactivas amplias sin superposición.
- Separador horizontal blanco al 12% de un píxel físico, con 10 pt de aire alrededor. Debajo, transcripción alineada a la izquierda, fuente de sistema de 17 pt, interlínea 23 pt, color #F6F5FA. Cursor violeta de 2 pt junto a la última palabra. Usar «Revisá el middleware de auth» para comparar con la referencia.
- Inicialmente «Escuchando…» en gris claro. Mostrar de una a tres líneas de transcripción, con desplazamiento suave hacia el final. Conservar íntegro el contenido aunque salga del área visible. Evitar saltos al revisar palabras parciales. Ofrecer ocultar el texto desde ajustes, visible por defecto.
- Sin logo, tarjetas, títulos ni mensajes promocionales en el widget. Icono de barra monocromático, una H original formada por barras de audio, con estado distinguible al grabar. Ajustes con tipografía de sistema y controles nativos o equivalentes accesibles.

### Movimiento y respuesta

Entrada en 180 ms desde 8 pt abajo, escala .97 a 1 y opacidad 0 a 1. El widget aparece al activar el atajo. Diferenciar «Preparando…» de captura real. La onda debe responder a mediciones del micrófono, con ataque aproximado de 35 ms, caída de 160 ms y puntos de 3 pt en silencio. Sin animaciones aleatorias en producción. La pausa congela tiempo, atenúa la onda y muestra «En pausa». La finalización conserva el texto mientras un brillo violeta recorre las barras. Una confirmación verde breve indica inserción exitosa y luego desaparece en 150 ms. Cancelar contrae y desvanece. Los errores persisten con una acción clara. Respetar movimiento reducido, contraste, VoiceOver y escalado. No anunciar cada fragmento a lectores de pantalla.

## 3 · Implementación técnica

Usá Rust estable, Tauri 2, Svelte y TypeScript estricto. Preferí CPAL para captura, whisper-rs con whisper.cpp y Metal para inferencia local en Apple Silicon. Ofrecé CPU como respaldo. Verificá compatibilidad, licencias, API y versiones en documentación oficial antes de fijar dependencias. Conservá lockfiles. Si una biblioteca impide un requisito, documentá la prueba y elegí la alternativa más pequeña que lo resuelva.

Separá responsabilidades con módulos comprobables. Evitá microservicios y abstracciones prematuras.

- Núcleo Rust con máquina de estados, identificador de sesión, reloj monotónico y cancelación. Estados de reposo, preparación, grabación, pausa, finalización, entrega, éxito, error recuperable y cancelación. Una sola sesión activa. Descartar eventos tardíos, serializar finalizar y cancelar, impedir doble inserción y liberar recursos en todas las salidas.
- Adaptadores de plataforma para panel, atajos, permisos, destino, portapapeles e inserción. En macOS evaluá NSPanel no activable mediante integración nativa, sin tomar foco al aparecer ni al hacer clic en controles. Verificá Spaces, pantalla completa, monitores y escalado Retina. Abrir Ajustes sí puede activar una ventana normal. Aislar AppKit y Metal mediante compilación condicional. Windows queda para la segunda etapa con su propio adaptador, sin prometer soporte antes de probarlo.
- Audio con callback breve, búfer acotado, sin inferencia, E/S ni bloqueos en el hilo de captura. Convertir estéreo a mono, normalizar y remuestrear al formato del motor, típicamente PCM mono de 16 kHz. Enviar a la vista únicamente niveles agregados, estados y texto. Actualizar niveles a 30–60 Hz durante grabación y apagar el bucle al cerrar. Detectar desbordamiento y desconexión sin perder audio silenciosamente.
- Inferencia en un worker dedicado. Modelo multilingüe local, empezar comparando base y small en la Mac disponible. Nunca usar variantes solo en inglés para español. Mostrar tamaño, licencia, procedencia y progreso antes de descargar. Validar hash de un manifiesto confiable, guardar de forma atómica, permitir cancelar, eliminar e importar modelo local. Mantener caliente según memoria y preferencia.
- Para texto en vivo, procesar ventanas solapadas con contexto acotado y estabilizar prefijos repetidos. Separar texto confirmado del tramo provisional. Fusionar por tiempos o tokens sin borrar repeticiones intencionales. Finalizar el último tramo al detenerse, sin reprocesar innecesariamente una sesión larga. Si el equipo se atrasa, reducir frecuencia de parciales y preservar el audio final. El silencio jamás debe inventar un prompt. No detener por una pausa natural al hablar.
- Inglés, español y detección automática. Usar un glosario local editable para términos como NestJS, JWT, PostgreSQL, Bookeame y SQS. Preservar negaciones, cifras, nombres y código. No reescribir intenciones con un LLM. No analizar repositorios sin consentimiento.
- IPC de Tauri mínimo y tipado. El backend controla acciones y permisos. Separar capacidades del widget y ajustes. Sin contenido remoto en las vistas. Persistir configuración versionada en el directorio de aplicación. Sin historial por defecto, sin guardar audio en disco y sin registrar transcripciones, portapapeles ni títulos sensibles en logs.

## 4 · Entrega de texto y límites de seguridad

Este es el principal riesgo técnico. Probalo al principio con una frase fija antes de integrar el modelo.

1. Capturar el destino inicial mediante identificadores disponibles de proceso, ventana y campo enfocado. Volver a comprobarlo antes de escribir. Si cambió la ventana, pestaña o campo, o hay dudas relevantes sobre el destino, conservar el resultado para copiar manualmente. No forzar el foco de regreso.
2. Rechazar campos seguros detectables. Nunca solicitar acceso total al disco. Pedir micrófono y accesibilidad en contexto, explicar el motivo y permitir reintentar tras concederlos. Si falta accesibilidad, ofrecer copia manual.
3. Probar inserción nativa donde sea fiable y pegado simulado como alternativa. Respetar selección y posición del cursor. Si se usa el portapapeles, preservar tipos y contenido restaurables, evitar sobrescribir cambios concurrentes y no restaurar antes de que el destino haya leído el texto. Si no puede hacerse de forma fiable, informar y ofrecer copia explícita. No reintentar automáticamente una inserción ambigua.
4. En terminal convertir saltos de línea a espacios y eliminar controles peligrosos. Nunca emitir Return automáticamente en una shell ni inferir que hay un agente solo porque Terminal está activo. En el primer lanzamiento dejar envío automático apagado. Habilitar el atajo de envío únicamente tras autorización por destino y verificación fiable del chat. Si la TUI no permite distinguir agente y shell, insertar sin enviar y dejar Return al usuario. Documentar esta limitación.
5. Si hay silencio, error, cancelación o transcripción vacía, jamás simular pegado ni Enter. Si falla la entrega, mantener el resultado en memoria y ofrecer Copiar, Reintentar con destino confirmado o Descartar. Distinguir «Copiado» de «Insertado». No afirmar confirmación que la API no proporciona.

## 5 · Primera ejecución y preferencias

Guiar al usuario por selección de micrófono y prueba de nivel, permisos, instalación de modelo y ensayo en un campo propio. Dejar claro cuándo comienza la captura. Proporcionar acceso desde el menú a idioma, entrada de audio, modelo, atajos, posición, vista previa, glosario, inicio con sesión y privacidad. Localizar interfaz en español e inglés. Pausar o cerrar debe detener la captura. Al dormir, bloquear la pantalla o perder el dispositivo, detener audio, invalidar entregas pendientes y no reanudar sin acción del usuario.

## 6 · Orden de ejecución

1. Hacer una prueba vertical en Mac con atajo real, panel sin foco e inserción de texto fijo en un destino de prueba. Resolver los riesgos de foco y permisos. Construir también una vista de desarrollo para recorrer todos los estados de Dictado con datos reproducibles.
2. Conectar micrófono y onda real. Probar pausa, silencio y cancelación. Comparar visualmente el panel con la referencia 04 sobre terminal oscura y ventana clara. Ajustar proporciones y registrar capturas.
3. Integrar modelo local, parciales, cronómetro, finalización y entrega. Probar el circuito entero sin red. Retirar datos simulados de la compilación de producción.
4. Completar primera ejecución, preferencias, accesibilidad, recuperación, pruebas automatizadas y mediciones. Empaquetar e instalar una compilación limpia.
5. Preparar publicación open source y dejar Windows, proveedores cloud, historial, traducción e indexación de repositorios en el roadmap. No adelantar esas funciones si comprometen el dictado básico.

## 7 · Evidencia de calidad y definición de terminado

Automatizá pruebas de transiciones, carreras, sesiones canceladas, remuestreo, recorte de controles, unión de parciales, contratos IPC y política de entrega. Agregá pruebas de componentes y capturas deterministas de escucha, pausa, tres líneas, procesamiento y error. Ejecutá formato Rust, Clippy, tests, chequeo de tipos, lint, pruebas frontend y build de producción. Incluí comandos exactos y CI reproducible. Usá audios sintéticos o autorizados para fixtures, nunca grabaciones personales por defecto.

Matriz manual con resultado aprobado, fallido o pendiente y motivo.

- Terminal de macOS y otra terminal disponible, Codex y Claude Code cuando estén instalados, editor de texto, navegador y chat. Usar borradores de prueba sin enviar mensajes reales.
- Cursor en medio de texto, selección, tildes, eñes, emojis, mezcla inglés/español, glosario, dictado de cinco minutos, silencio y ruido. Verificar que al decir «no borres la tabla» se conserva la negación.
- Cien ciclos de iniciar y detener, doble atajo, cancelar mientras se calcula, pausa larga, cerrar la app destino, cambiar de pestaña, cambio de portapapeles, permisos denegados, micrófono desconectado, modelo corrupto, suspensión y dos monitores.
- Cero envíos involuntarios, inserciones duplicadas y modificaciones del campo al cancelar. Cero captura en reposo y cero solicitudes externas durante dictado offline. Comprobar en una instalación empaquetada además del modo desarrollo.

Medir y publicar metodología con hardware, versión de macOS, modelo, backend, duración, número de muestras y percentiles p50/p95. Metas iniciales en caliente para frases de 10–20 segundos en Apple Silicon: panel visible en 150 ms, reacción de onda en 100 ms, primer parcial en 1.5 s y entrega en 1 s desde finalizar. Medir arranque en frío, uso CPU en reposo, memoria con y sin modelo, precisión de términos técnicos y evolución tras sesiones repetidas. Son objetivos de diseño. No inventar resultados ni ocultar incumplimientos.

## 8 · Entrega del producto

Entregar código fuente, scripts de desarrollo y empaquetado, README en inglés y guía en español, arquitectura breve, política de privacidad, guía de contribución, licencias de dependencias y modelos, changelog y checklist de lanzamiento. Proponer MIT para código propio si no existe licencia y dejar la elección final al propietario antes de publicar. Verificar disponibilidad del nombre Hush e identificador antes de distribuir públicamente. Usar identificador de desarrollo estable durante pruebas.

Preparar .app y .dmg para Apple Silicon cuando el entorno lo permita. Incluir descripción de uso del micrófono, permisos mínimos, iconos y procedimiento de firma y notarización. Nunca guardar secretos en el repositorio. Si faltan credenciales, entregar el build local sin firmar para distribución y señalar exactamente qué impide publicar. No indicar al usuario que desactive protecciones del sistema.

Al terminar, mostrar cómo instalar, iniciar, dictar y cancelar, ubicación de artefactos, capturas del widget real, resultados de pruebas y limitaciones. Separar con claridad lo implementado, lo verificado en hardware y lo pendiente. Si el entorno no es macOS, completar el núcleo portable y la vista de desarrollo, dejar instrucciones precisas para la comprobación nativa y evitar declarar lista la app para Mac.
