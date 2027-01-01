masthead-all-projects = Todos los proyectos
masthead-views = Vistas
view-write = Escribir
view-read = Leer
view-board = Tablero
view-outline = Esquema
view-ideas = Ideas
view-comments = Comentarios
status-bar = Estado

theme = Tema
theme-light = Claro
theme-system = Según el sistema
theme-dark = Oscuro

language = Idioma
masthead-more = Más
masthead-this-project = Este proyecto
demo-note-label = Sobre esta demo
demo-note-title = Demo
demo-note = Tu trabajo solo se guarda en este navegador. No uses la demo para trabajo real.
demo-note-link = Ir a weaveling.de
demo-note-afresh = Empezar de nuevo
demo-note-afresh-asked = ¿Borrar todo tu trabajo en la demo y empezar de nuevo?
demo-note-hide = Ocultar
demo-note-show = Mostrar la nota sobre la demo
language-machine-translated = { $language } (traducción automática)

workspace-heading = Tus proyectos
workspace-tagline = Tráenos tus pequeñas y frágiles ideas para historias, y te ayudaremos a tejerlas hasta formar una gran epopeya.
loading = Cargando…
workspace-empty = Todavía no hay proyectos. Toda epopeya empieza siendo un pequeño desorden.
workspace-trash-link = Papelera, { $count } { $count ->
        [one] proyecto
       *[other] proyectos
    }

new-project-working-title = Un título provisional…
new-project-create = Crear
new-project-dialog = Nuevo proyecto
new-project-confirm = Crear proyecto
new-project-setting-up = Preparando tu proyecto…

project-more-actions = Más acciones
project-rename = Cambiar el nombre
project-trash = Mover a la papelera
project-rename-save = Guardar
project-rename-cancel = Cancelar

trash-project-dialog = ¿Mover este proyecto a la papelera?
trash-project-fate = «{ $name }» se puede restaurar desde la papelera durante 30 días. Después desaparecerá para siempre.
trash-project-confirm = Mover a la papelera
trash-heading = Papelera
trash-empty = La papelera está vacía.
trash-kept-until = Se puede restaurar hasta el { $moment }
trash-gone-soon = { $days ->
        [one] Desaparece para siempre en 1 día
       *[other] Desaparece para siempre en { $days } días
    }
trash-restore = Restaurar
project-trash-lead = Las escenas e ideas eliminadas de este proyecto se quedan aquí 30 días. Después desaparecen para siempre.
project-trash-link = Papelera, { $count } { $count ->
        [one] elemento eliminado
       *[other] elementos eliminados
    }
trashed-kind-scene = Escena
trashed-kind-idea = Idea
trashed-kind-comment = Comentario
trashed-comment-untitled = Un comentario sin texto
trashed-within-reading-copy = En «{ $copy }»
trashed-within-comment = Una respuesta
trashed-taken-along-comment = { $count ->
        [one] 1 respuesta
       *[other] { $count } respuestas
    }
trashed-private = Solo tú
trashed-by = Eliminada por { $who }
trash-delete-now = Eliminar ya
asked-delete-now = ¿Eliminar para siempre?
asked-delete-now-told = «{ $title }» desaparecerá para siempre. No se puede deshacer.


details-title = Título
details-work-language = Idioma de la obra
details-work-language-unset = Sin indicar
details-work-language-hint = El idioma en que está escrita tu obra. La división de palabras y las comillas siguen este idioma.
details-quotation = Comillas
details-quotation-as-the-language-has-it = Las predeterminadas del idioma, { $marks }
details-quotation-hint = Los signos que se ponen alrededor de los diálogos al escribir ".
details-description = Descripción
details-description-placeholder = De qué trata la obra, en pocas líneas. Opcional.

work-language-de = Alemán (Deutsch)
work-language-en = Inglés (English)
work-language-fr = Francés (Français)
work-language-es = Español
work-language-it = Italiano
work-language-nl = Neerlandés (Nederlands)
work-language-pt = Portugués (Português)
work-language-pl = Polaco (Polski)
work-language-sv = Sueco (Svenska)
work-language-da = Danés (Dansk)
work-language-nb = Noruego (Norsk)
work-language-fi = Finés (Suomi)
work-language-cs = Checo (Čeština)

project-details = Detalles del proyecto
project-details-save = Guardar
project-details-changing-the-marks = Cambiar las comillas de { $from } a { $to } las reescribe en todas las escenas de la obra. En una obra larga, eso lleva un rato.
project-details-back = Volver
project-details-change-the-marks = Cambiar las comillas

restyling = Reescribiendo las comillas
restyling-waiting = Reescribiendo las comillas…
restyling-running = Reescribiendo las comillas: { $done } de { $total } { $total ->
        [one] escena
       *[other] escenas
    }.
restyling-finished = Todas las escenas usan ahora { $marks }.
restyling-close = Cerrar

problem-not-found =
    { $subject ->
        [account] Esa cuenta ya no existe.
        [appearances] Esas apariciones ya no existen.
        [board] Ese tablero ya no existe.
        [comment] Ese comentario ya no existe.
        [idea] Esa idea ya no existe.
        [outline] Ese esquema ya no existe.
        [project] Ese proyecto ya no existe.
        [refusal] Ese rechazo ya no existe.
        [scene] Esa escena ya no existe.
        [word-counts] Esos recuentos de palabras ya no existen.
        [work] Esa obra ya no existe.
        [copy] Esa copia de lectura ya no existe.
       *[other] Eso ya no existe.
    }
problem-outdated =
    { $subject ->
        [appearances] Otra persona cambió estas apariciones mientras tanto. Cierra esto y vuelve a abrirlo para ver la versión más reciente.
        [board] Otra persona cambió este tablero mientras tanto. Cierra esto y vuelve a abrirlo para ver la versión más reciente.
        [idea] Otra persona cambió esta idea mientras tanto. Cierra esto y vuelve a abrirla para ver la versión más reciente.
        [outline] Otra persona cambió este esquema mientras tanto. Cierra esto y vuelve a abrirlo para ver la versión más reciente.
        [project] Otra persona cambió este proyecto mientras tanto. Cierra esto y vuelve a abrirlo para ver la versión más reciente.
        [refusal] Otra persona cambió este rechazo mientras tanto. Cierra esto y vuelve a abrirlo para ver la versión más reciente.
        [scene] Otra persona cambió esta escena mientras tanto. Cierra esto y vuelve a abrirla para ver la versión más reciente.
        [word-counts] Otra persona cambió estos recuentos de palabras mientras tanto. Cierra esto y vuelve a abrirlo para ver la versión más reciente.
       *[other] Otra persona cambió esto mientras tanto. Cierra esto y vuelve a abrirlo para ver la versión más reciente.
    }
problem-overtaken = Alguien más lo cambió mientras tanto, así que no se pudo hacer.
problem-offline = No se pudo conectar con el servidor. Inténtalo de nuevo en un momento.
problem-unexpected = Algo inesperado salió mal. Inténtalo de nuevo.
problem-dismiss = Descartar

refused-project-id-invalid = Eso no es un ID de proyecto válido.
refused-project-name-blank = Un proyecto necesita un título.
refused-project-name-control-character = Un título no puede contener caracteres de control.
refused-project-name-too-long = Un título puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-project-not-yet-open = Tu proyecto se ha creado, pero todavía no se puede abrir. Aparecerá en tu lista en un momento.
refused-work-language-not-a-tag = «{ $tag }» no es una etiqueta de idioma como «de», «en» o «en-GB».
refused-quotation-marks-unknown = Weaveling no conoce las comillas «{ $name }».
refused-project-description-control-character = Una descripción no puede contener caracteres de control, salvo saltos de línea.
refused-project-description-too-long = Una descripción puede tener como máximo { $max } caracteres; esta tiene { $actual }.
refused-project-trashed = Este proyecto se ha movido a la papelera mientras tanto.
refused-project-not-trashed = Este proyecto no está en la papelera.
refused-not-an-owner = Solo quien es propietario de este proyecto puede hacer esto.
refused-last-owner = Un proyecto necesita al menos a una persona propietaria. Haz propietaria a otra persona primero.
refused-not-a-member = Esta persona no es miembro de este proyecto.
refused-role-unknown = Ese rol no existe en un proyecto.
refused-nobody-invited = Escribe una dirección o elige a alguien para invitar.
refused-too-many-invited = Se pueden invitar como mucho { $max } personas a la vez.
refused-channel-not-offered = Este tipo de aviso no llega por esa vía.
refused-member-leaving = Esta cuenta está a punto de eliminarse, así que su rol no se puede cambiar.
refused-not-an-author = Solo quien escribe en este proyecto puede hacer esto.
refused-reading-copy-moment-unreadable = No se pudo leer esa fecha.
refused-reading-copy-not-yours = Solo quien hizo esta copia, o un propietario del proyecto, puede cambiarla.
refused-reading-copy-name-blank = Una copia necesita un nombre.
refused-reading-copy-name-control-character = El nombre de una copia no puede contener caracteres de control.
refused-reading-copy-name-too-long = El nombre de una copia puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-reading-copy-outside-the-work = Lo que elegiste compartir ya no está en la obra, o termina antes de empezar.
refused-reading-copy-open-beyond-deletion = Una copia no puede seguir abierta después de borrarse.
refused-reading-copy-times-earlier = Las fechas de una copia solo pueden moverse más tarde.
refused-comment-text-blank = Un comentario necesita unas palabras.
refused-comment-text-control-character = Un comentario no puede contener caracteres de control.
refused-comment-text-too-long = Un comentario puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-comment-text-link-unsafe = Un enlace solo puede llevar a una página web o a una dirección de correo.
refused-comment-passage-empty = Selecciona al menos un carácter del texto para comentarlo.
refused-comment-text-link-too-long = Un enlace puede tener como máximo { $max } caracteres.
refused-comment-text-too-many-mentions = Un comentario puede mencionar como máximo a { $max } personas.
refused-comment-passage-too-long = Este pasaje es demasiado largo. Selecciona como máximo { $max } caracteres.
refused-comment-passage-too-deep = Este pasaje está demasiado hondo en el texto. No se puede señalar.
refused-comment-not-yours = Solo quien escribió este comentario puede cambiarlo.
refused-comment-too-many-counted = Como mucho se piden { $max } a la vez.
refused-comment-place-unnamed = Los comentarios se piden sobre copias de lectura, en un proyecto, sobre escenas o sobre secciones, solo uno de ellos.
refused-comment-status-unknown = Los comentarios están pendientes o hechos; no se pide otra cosa.
refused-comment-seen-by-unknown = Los comentarios los ven los lectores o los miembros; no se pide otra cosa.
refused-comment-within-no-project = Los comentarios de una parte de la obra se piden en un proyecto. Falta el proyecto.
refused-comment-order-unknown = Los comentarios se listan de más antiguo o más reciente primero.
refused-comment-subject-unknown = Los comentarios se dan sobre copias de lectura.
refused-comment-place-unknown = Un lugar del texto es una escena o una sección.
refused-comment-giver-unknown = Los comentarios se dan en local o desde una cuenta.
refused-comment-reading-copy-closed = Esta copia de lectura está cerrada, ya no se pueden dejar comentarios en ella.
refused-comment-reading-copy-unknown = Esta copia de lectura aún se está preparando. Inténtalo de nuevo en un momento.
refused-comment-marked-by-authors = Solo quienes escriben o poseen el proyecto marcan los comentarios como hechos.
refused-comment-for-the-readers-by-authors = Solo los autores y propietarios del proyecto escriben comentarios para los lectores.
refused-comment-only-me-by-members = Solo los miembros del proyecto escriben comentarios solo para sí.
refused-comment-no-readers-there = Solo los miembros ven aquello sobre lo que trata este comentario. Así que no puede ser para los lectores.
refused-comment-reply-not-marked = Una respuesta nunca se marca como hecha; marca en su lugar el comentario al que responde.
refused-comment-replied-to-by-others = Otra persona respondió a este comentario, así que quién lo ve no cambia.
refused-comment-reply-follows-its-thread = Una respuesta la ve quien ve el comentario. Solo cambia con él.
refused-comment-mention-unknown = Solo se puede mencionar a alguien del proyecto.
refused-guests-purpose-blank = Di para qué es el enlace.
refused-guests-purpose-too-long = Para qué es el enlace puede tener como máximo { $max } caracteres.
refused-guests-purpose-control-character = Para qué es el enlace tiene que caber en una línea.
refused-guests-password-blank = La contraseña tiene que decir algo.
refused-guests-password-too-long = La contraseña puede tener como máximo { $max } caracteres.
refused-guests-nobody-may-join = Al menos una persona tiene que poder unirse con el enlace.
refused-guests-too-many-people = Se pueden invitar como mucho { $max } personas a la vez.
refused-guests-not-for-an-address = Solo se puede enviar por correo un enlace hecho para una dirección de correo.
refused-guests-subject-closed = Esta copia está cerrada, así que nadie podría unirse con un enlace nuevo.
refused-guests-invitations-for-authors = Solo los propietarios y autores del proyecto lo comparten por enlaces.
refused-guests-name-blank = Indica el nombre que verán los autores.
refused-guests-name-too-long = El nombre puede tener como máximo { $max } caracteres.
refused-guests-name-control-character = El nombre tiene que caber en una línea.
refused-guests-email-invalid = Eso no parece una dirección de correo.
refused-blocks-for-accounts = Solo una cuenta con la sesión iniciada puede hacer eso.
refused-blocks-email-invalid = Eso no parece una dirección de correo.
refused-blocks-tries-held-back = Ya se pidió varias veces un enlace para esta dirección. Vuelve a intentarlo en unos minutos.
refused-blocks-not-blockable = Eso no se puede bloquear: un proyecto solo para invitarte, esta instancia solo para escribirte.
refused-guests-password-wrong = Esa contraseña no es correcta.
refused-guests-tries-held-back = Demasiados intentos. Vuelve a intentarlo en unos minutos.
refused-guests-invitation-full = Ya se unieron todos para quienes era este enlace.
refused-guests-already-member = Ya eres miembro de este proyecto, así que lo lees allí.
refused-guests-shut-out = Los autores te lo cerraron.
refused-guests-no-session = Sigue tu propio enlace para volver a entrar.
refused-board-id-invalid = Eso no es un ID de tablero válido.
refused-idea-already-pinned = Esta idea ya está en el tablero.
refused-idea-not-pinned = Esta idea no está en el tablero.
refused-card-shapeless = Una tarjeta necesita ancho y alto.
refused-card-out-of-reach = Una tarjeta no puede ir tan lejos ni ser tan grande.
refused-board-discarded = Este tablero se ha descartado mientras tanto.
refused-idea-id-invalid = Eso no es un ID de idea válido.
refused-idea-title-control-character = El título de una idea no puede contener caracteres de control.
refused-idea-title-too-long = El título de una idea puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-idea-in-the-trash = Esta idea está en la papelera. Restáurala primero.
refused-idea-not-in-the-trash = Esta idea ya no está en la papelera.
refused-scene-in-the-trash = Esta escena está en la papelera. Restáurala primero.
refused-scene-not-in-the-trash = Esta escena ya no está en la papelera.
refused-outline-id-invalid = Eso no es un ID de esquema válido.
refused-section-title-control-character = El título de una sección no puede contener caracteres de control.
refused-section-title-too-long = El título de una sección puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-outline-holds-no-such-kind = Un esquema contiene escenas e ideas, y nada más.
refused-section-not-found = Esta sección ya no está en el esquema.
refused-section-would-contain-itself = Una sección no puede moverse dentro de sí misma.
refused-section-neighbour-not-found = El elemento al que debía seguir ya no está.
refused-section-already-there = Esta sección ya está en el esquema.
refused-section-not-removed = Esta sección ya no se puede restaurar.
refused-not-in-the-outline = Esto no está en el esquema.
refused-outline-discarded = Este esquema se ha descartado mientras tanto.
refused-scene-id-invalid = Eso no es un ID de escena válido.
refused-scene-title-control-character = El título de una escena no puede contener caracteres de control.
refused-scene-title-too-long = El título de una escena puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-quotation-never-restyled = Las comillas de esta obra nunca se reescribieron.

untitled = Sin título
board = Tablero
board-not-on-it = Fuera del tablero · { $count }
board-waiting = Ideas fuera del tablero
board-every-idea-pinned = Todas las ideas están en el tablero.
board-how-to-pin = Haz clic en una idea para fijarla donde haya sitio.
board-pin = Fijar { $idea }
board-actions = Acciones para { $idea }
board-rename = Cambiar el nombre de { $idea }
board-open = Abrir { $idea }
board-unpin = Quitar { $idea } del tablero
idea-asked = ¿Cuál es la idea?
board-zoom = Zoom
board-zoom-out = Alejar
board-zoom-reset = Restablecer el zoom
board-zoom-in = Acercar
tray = Bandeja
inspector = Inspector
inspector-idea-name = Nombre de la idea
inspector-appears-in = Aparece en
inspector-appears-nowhere = Todavía no está en la obra. Ninguna sección ni escena la usa.
board-resize =
    { $side ->
        [top] Cambiar el tamaño de { $idea } desde arriba
        [bottom] Cambiar el tamaño de { $idea } desde abajo
        [left] Cambiar el tamaño de { $idea } desde la izquierda
        [right] Cambiar el tamaño de { $idea } desde la derecha
        [top-left] Cambiar el tamaño de { $idea } desde arriba a la izquierda
        [top-right] Cambiar el tamaño de { $idea } desde arriba a la derecha
        [bottom-left] Cambiar el tamaño de { $idea } desde abajo a la izquierda
        [bottom-right] Cambiar el tamaño de { $idea } desde abajo a la derecha
       *[other] Cambiar el tamaño de { $idea }
    }
drawer-close =
    { $drawer ->
        [tray] Cerrar la bandeja
        [contents] Cerrar el índice
        [comments] Cerrar los comentarios
       *[other] Cerrar
    }
drawer-resize =
    { $drawer ->
        [tray] Cambiar el ancho de la bandeja
        [contents] Cambiar el ancho del índice
        [comments] Cambiar el tamaño de los comentarios
       *[other] Cambiar el ancho
    }

scene-empty = Vacía
outline-manuscript = Manuscrito
outline-the-manuscript = El manuscrito
outline-nothing-yet = Todavía no hay nada en la obra. Añade una sección para empezar.
outline-add-section = Añadir una sección
outline-not-in-the-work = Fuera de la obra · { $count }
outline-scenes = Escenas
outline-ideas = Ideas
outline-fold = Plegar { $section }
outline-section = Sección { $section }
outline-actions = Acciones para { $section }
outline-move = Mover { $section }
outline-move-earlier = Adelantar { $section }
outline-move-later = Atrasar { $section }
outline-promote = Subir de nivel { $section }
outline-demote = Bajar de nivel { $section }
outline-write-in = Escribir en { $section }
outline-remove = Quitar { $section }
outline-take-out = Sacar { $name } de la obra
outline-scenes-waiting = Escenas fuera de la obra
outline-every-scene-placed = Cada escena tiene su sitio en la obra.
outline-ideas-waiting = Ideas fuera de la obra
outline-place = Colocar { $name }
outline-how-to-place = Arrástrala a una sección, o haz clic en ella y luego donde debe ir. Una escena pasa a formar parte de la obra. Una idea pasa a ser una nota a su lado.
renamed-meanwhile = Renombrado mientras tanto
renamed-meanwhile-told = Mientras editabas este título, alguien lo renombró a «{ $theirs }». El tuyo es «{ $mine }».
renamed-meanwhile-theirs = Quedarse con el suyo
renamed-meanwhile-mine = Mantener el mío

ideas = Ideas
ideas-capture = Apuntar
ideas-empty = Todavía no hay ideas. Lanza una idea y mira adónde lleva.
idea-opening = Abriendo…

work = La obra
writing-sides = Lados de la obra
writing-side-work = La obra
writing-side-loose = Fuera de la obra
writing-every-scene-placed = Todas las escenas están en la obra.
heading-untitled = Sección sin título
heading-first = La primera sección de tu obra
heading-next = Una sección nueva
scene-invitation = Una escena vacía. Empieza a escribir…
scene-text = Texto de la escena
scene-next = Una escena nueva
scene-an-empty-one = Una escena vacía
status-focus = Modo concentración
status-focus-hint = Modo concentración (Ctrl+Mayús+F)
undo-hint = Deshacer (Ctrl+Z)
redo-hint = Rehacer (Ctrl+Y)
status-more = Más
writing-settings = Ajustes de escritura
count-whole-work = Contar toda la obra
count-section = Contar la sección en la que escribes
count-section-shown = Contar la sección mostrada
digit-group = { "." }
words =
    { $count ->
        [one] { $shown } palabra
       *[other] { $shown } palabras
    }
words-not-in-the-work = { $words } fuera de la obra
words-in-the-work = { $words } en la obra
words-in-section = { $words } en «{ $section }»
words-in-this-section = { $words } en esta sección
saving = Guardando…
all-saved = Todo guardado
setting-spelling = Revisar la ortografía
setting-spelling-hint = Subraya las palabras que el diccionario del navegador no conoce.
setting-justified = Texto justificado
setting-justified-hint = Alinea las líneas por ambos lados como una página impresa y divide las palabras en el idioma de la obra.
setting-typewriter = Desplazamiento de máquina de escribir
setting-typewriter-hint = Mantiene la línea que escribes en el centro de la ventana.
settings-close = Cerrar
contents = Índice
this-scene = Esta escena
where-you-are = Dónde estás
path = Ruta
path-home = Inicio
path-fold = El resto de la ruta
section-shown = Sección mostrada
section-shown-whole-work = Toda la obra
path-invitation = Invitación
path-missing = No encontrado
quiet-rearranged = Alguien más reorganizó la obra en torno a «{ $section }».
quiet-removed = Alguien más quitó «{ $section }».
quiet-overtaken = Alguien más cambió la obra mientras tanto, así que no se pudo hacer. Ahora ves la versión actual.
going-back = Volver a donde lo dejaste

move-scene = Mover la escena
drag-to-move = Arrastrar para mover
scene-actions = Acciones de la escena
menu-rename = Cambiar el nombre
menu-take-out = Sacar de la obra
menu-bring-in = Llevar a la obra…
menu-share-copy = Compartir…
menu-delete-scene = Eliminar la escena
section-actions = Acciones de la sección
menu-nest = Anidar bajo la sección anterior
menu-lift = Subir un nivel
menu-remove-section = Quitar la sección
add-here = Añadir aquí
menu-new-scene = Escena nueva
menu-new-section = Sección nueva
menu-new-top-level-section = Sección nueva de primer nivel
menu-bring-back = Recuperar una escena…
scene-title = Título de la escena
menu-button-title = { $menu } ({ $keys })
keys-tab = Tab
keys-shift-tab = Mayús+Tab
keys-shift-f10 = Mayús+F10
cancel = Cancelar
wizard-step = Paso { $step } de { $count } · { $named }
wizard-next = Siguiente
wizard-back = Atrás
asked-keep-writing = Seguir escribiendo
answer-delete = Eliminar
answer-remove = Quitar
answer-show-it = Mostrarla
answer-discard = Descartar
answer-put-at-end = Ponerla al final de la obra
answer-take-out = Sacar de la obra
answer-move-to-trash = Mover a la papelera
removed-meanwhile = Quitada mientras tanto
removed-meanwhile-told-unnamed = Alguien más quitó «{ $section }». Tu escena está ahora entre las escenas que no están en la obra.
removed-meanwhile-told = Alguien más quitó «{ $section }». Tu escena «{ $scene }» está ahora entre las escenas que no están en la obra.
place-gone = Su sitio ya no está
place-gone-scene = Alguien más quitó el lugar al que iba tu escena nueva. Empieza «{ $begins }».
place-gone-section = Alguien más quitó el elemento detrás del que iba tu sección nueva «{ $section }».
renamed-meanwhile-heading-told = Mientras editabas este encabezado, alguien lo renombró a «{ $theirs }». El tuyo es «{ $mine }».
asked-remove-section = ¿Quitar esta sección?
asked-remove-section-told = Sus escenas salen de la obra, pero no se eliminan. Las encontrarás entre las escenas que no están en la obra. Las secciones de dentro suben un nivel.
asked-remove-chosen = ¿Quitar lo elegido?
chosen-scenes =
    { $scenes ->
        [one] { $scenes } escena elegida.
       *[other] { $scenes } escenas elegidas.
    }
chosen-sections =
    { $sections ->
        [one] { $sections } sección elegida.
       *[other] { $sections } secciones elegidas.
    }
chosen-both =
    { $scenes ->
        [one] { $scenes } escena
       *[other] { $scenes } escenas
    } y { $sections ->
        [one] { $sections } sección
       *[other] { $sections } secciones
    } elegidas.
chosen-whole = Cada sección se quita junto con las secciones que contiene y todas sus escenas.
chosen-ways-work = Si las sacas de la obra, las escenas pasan a las escenas que no están en la obra. Si las mueves a la papelera, puedes restaurarlas allí durante 30 días.
chosen-ways-loose = Si las mueves a la papelera, puedes restaurarlas allí durante 30 días.
placing = Llevar a la obra
placing-told-unnamed = La escena va al final de la sección que elijas.
placing-told = «{ $scene }» va al final de la sección que elijas.
placing-sections = Secciones de la obra
bring-back = Recuperar una escena
looking = Buscando…
bring-back-none = Todas las escenas ya están en la obra.
bring-back-told = Estas escenas no están en la obra. La que elijas entra donde hiciste clic.
bring-back-find = Buscar una escena
bring-back-no-match = Ninguna escena coincide.

contents-unfold-all = Desplegar todo
contents-fold-all = Plegar todo
contents-not-done = { $count ->
        [one] 1 comentario pendiente
       *[other] { $count } comentarios pendientes
    }
contents-unfold = Desplegar { $section }
reading-reading = Leyendo
reading-live = La obra tal como está ahora
reading-live-mark = En vivo
reading-what-to-read = Qué leer
reading-copies = Copias de lectura · { $count }
reading-no-copies = Todavía no hay copias de lectura.
reading-copy = Copia de lectura
copy-by-you = Tú
copy-by-a-former-member = Un antiguo miembro
comments = Comentarios
comments-nothing-yet = Aún no se ha dicho nada sobre esta copia.
comments-nobody-reads = Nadie lee esta copia todavía
comments-nobody-reads-comment-first = Antes de compartirla puedes dejar comentarios para tus lectores. Explica una decisión o pide comentarios detallados. Selecciona un pasaje, elige Comentar y luego Los lectores.
comments-your-drafts = Tus borradores · { $count }
comments-your-drafts-named = Tus borradores
comments-drafts-only-you = solo tú los ves
comments-delete = Borrar
comments-delete-draft = Borrar este borrador
comments-on-section = Sobre «{ $section }»
comments-on-scene = Sobre una escena de «{ $section }»
comments-on-whole = Sobre toda la copia
comments-quote = «{ $quote }»
comments-show-in-the-text = Mostrarlo en el texto
comments-comment-on-whole = Comentar toda la copia
comments-comment-on-section = Comentar «{ $section }»
comments-comment-on-this-scene = Comentar esta escena
comments-comment-on-passage = Comentar
comments-new-draft = Un borrador nuevo
comments-comment = Comentar
comments-new-comment = Un comentario nuevo
comments-not-kept = Tu comentario no se guardó. Inténtalo de nuevo.
comments-seen-by = Lo ven
comments-seen-by-anyone = Cualquiera
comments-seen-by-members = Los miembros
comments-seen-by-readers = Los lectores
comments-seen-by-you-and-the-authors = Tú y los autores
comments-seen-by-only-me = Solo yo
comments-seen-by-readers-hint = Una vez enviado, todos los lectores de esta copia lo ven, también los invitados. Pueden responderlo.
comments-seen-by-only-me-hint = Solo tú lo ves, también una vez enviado.
comments-seen-by-held = Otra persona respondió, así que quién lo ve no cambia.
comments-your-comment = Tu comentario
comments-your-comment-placeholder = ¿Qué te parece?
comments-save-draft = Guardar el borrador
comments-change = Cambiar
comments-change-draft = Cambiar este borrador
comments-submit = { $count ->
        [one] Enviar 1 comentario
       *[other] Enviar { $count } comentarios
    }
comments-submit-hint = Una vez enviados, todos en el proyecto los ven.
comments-submit-hint-readers = Una vez enviados, los miembros los ven. Los que son para los lectores los ven todos los lectores de esta copia, también los invitados.
comments-reply-read-by-the-guest = { $guest } es invitado y también lee tu respuesta.
comments-reply-reaches-guests-named = Los invitados de esta copia ven tu respuesta solo si los nombras con @.
comments-reply-seen-by-authors = Solo tú y los autores ven tu respuesta.
comments-submit-asked = ¿Enviar tus comentarios?
comments-submit-fate = { $count ->
        [one] Una vez enviado, todos en el proyecto ven tu comentario. Después aún puedes cambiarlo o borrarlo.
       *[other] Una vez enviados, todos en el proyecto ven tus { $count } comentarios. Después aún puedes cambiarlos o borrarlos.
    }
comments-submit-fate-readers = { $count ->
        [one] Todos los lectores de esta copia ven tu comentario para los lectores, también los invitados.
       *[other] Todos los lectores de esta copia ven tus { $count } comentarios para los lectores, también los invitados.
    }
comments-submit-fate-only-me = { $count ->
        [one] Solo tú ves tu comentario marcado «Solo yo», también una vez enviado.
       *[other] Solo tú ves tus { $count } comentarios marcados «Solo yo», también una vez enviados.
    }
comments-submit-cancel = Todavía no
comments-given = Comentarios · { $count }
comments-given-named = Comentarios enviados
comments-showing = Mostrar
comments-not-done = Pendientes · { $count }
comments-done = Hechos · { $count }
comments-by-reader = Por lector
comments-none-not-done = No queda nada pendiente.
comments-none-done = Nada marcado como hecho todavía.
comments-you = Tú
comments-by-a-former-member = Un antiguo miembro
comments-erased = Comentario eliminado
comments-erased-writer = Eliminado
comments-guest = Invitado
comments-giver-guest = { $name } (invitado)
comments-edited = editado
comments-mark-done = Hecho
comments-marked-done = Hecho
comments-none-on-scene = Todavía no hay comentarios sobre esta escena.
comments-on-the-scene = Sobre la escena entera
comments-none-on-section = Todavía no hay comentarios sobre esta sección.
comments-on-the-section = Sobre la sección entera
comments-flag = { $count ->
        [one] 1 comentario pendiente sobre esta escena
       *[other] { $count } comentarios pendientes sobre esta escena
    }
comments-flag-section = { $count ->
        [one] 1 comentario pendiente sobre esta sección
       *[other] { $count } comentarios pendientes sobre esta sección
    }
comments-marks = Comentarios en el texto
comments-marks-hide = Ocultar los comentarios en el texto
comments-marks-show = Mostrar los comentarios en el texto
comments-open-in-copy = Abrir en la copia
comments-show-done = Mostrar hechos · { $count }
comments-filter-pending = Pendientes
comments-filter-done = Hechos
comments-filter-all = Todos
comments-newest-first = Más recientes primero
comments-oldest-first = Más antiguos primero
comments-about = Sobre
comments-about-anything = Todo
comments-about-copies = Copias de lectura
comments-by = De
comments-by-everyone = Todos
comments-in-copy = en «{ $copy }»
comments-kind-text = Texto
comments-whole-work = La obra entera
comments-none-yet = Todavía no hay comentarios. Pide a tus lectores de prueba comentarios sobre una copia de lectura.
comments-to-reading = A la vista de lectura
comments-show-more = Mostrar más
comments-pending-tab = { $count ->
        [one] 1 comentario pendiente
       *[other] { $count } comentarios pendientes
    }
comments-given-since = { $count ->
        [one] Un comentario nuevo · Mostrarlo
       *[other] { $count } comentarios nuevos · Mostrarlos
    }
comments-hide-done = Ocultar hechos
comments-mark-done-title = Marcar como hecho
mark-card = Comentarios sobre estas palabras
mark-card-replies = { $count ->
        [one] 1 respuesta
       *[other] { $count } respuestas
    }
mark-card-done = hecho
mark-card-more = { $count ->
        [one] 1 más sobre estas palabras
       *[other] { $count } más sobre estas palabras
    }
mark-card-open = Abrir en la columna
mark-card-in-copy = En «{ $copy }»
mark-card-inspector = Mostrar en el inspector
comments-mark-not-done-title = Marcar como pendiente
comments-change-comment = Cambiar este comentario
comments-delete-comment = Borrar este comentario
comments-delete-yours-asked = ¿Borrar para siempre tu comentario?
comments-piece = Comentario
comments-all = Todos los comentarios
comments-piece-not-there = Este comentario no existe, o ya no.
comments-on-its-page = Este comentario en una página propia, para enlazarlo
comments-open-page = Abrir en una página propia
comments-copy-link = Copiar enlace
comments-mention-someone = Mencionar a alguien
comments-replies-named = Respuestas
comments-replies = { $count ->
        [one] 1 respuesta
       *[other] { $count } respuestas
    }
comments-hide-replies = Ocultar respuestas
comments-reply = Responder
comments-reply-to-comment = Responder a este comentario
comments-reply-to-reply = Responder a esta respuesta
comments-send-reply = Enviar respuesta
comments-save-reply = Guardar la respuesta
comments-change-reply = Cambiar esta respuesta
comments-delete-reply = Borrar esta respuesta
comments-delete-reply-asked = ¿Borrar para siempre tu respuesta?
comments-delete-theirs-asked = ¿Borrar para siempre este comentario de { $who }?
comments-delete-erased-asked = ¿Quitar este comentario eliminado para siempre?
comments-delete-theirs-fate = Desaparece para todos y no se puede recuperar.
comments-delete-keep = Conservarlo
comments-delete-for-good = Borrar para siempre
comment-on-live = Tu comentario va a una copia de lectura
comment-on-live-why = La obra sigue cambiando, así que los comentarios se guardan en una copia de lectura: la obra entera, congelada tal como está ahora. Todos en el proyecto la encuentran entre las copias, y tú pasas a ella. Tu comentario empieza como un borrador que solo tú ves; envíalo, con otros, cuando estés listo.
comment-on-live-name = Nombre de la copia
comment-on-live-open = Abierta a comentarios
comment-on-live-open-until = 30 días, hasta el { $day }
comment-on-live-deleted = Se borra con sus comentarios
comment-on-live-deleted-on = tras 90 días, el { $day }
comment-on-live-later = Puedes cambiar el nombre de la copia y ampliar ambas fechas más tarde.
comment-on-live-make = Hacer la copia y guardar el borrador
comment-on-live-passage-changed = La escena cambió antes de hacer la copia, así que tu borrador trata de la escena entera. Vuelve a seleccionar el pasaje para comentarlo.
copy-extent-work = toda la obra
copy-extent-sections = { $count ->
        [one] una sección
       *[other] { $count } secciones
    }
copy-extent-scenes = { $count ->
        [one] una escena
       *[other] { $count } escenas
    }
copy-open-until = Abierta hasta el { $day }
copy-open-no-end = Abierta, sin fin
copy-closed-since = Cerrada el { $day }
copy-deleted-on = Se elimina el { $day }
copy-kept = Se guarda para siempre
copy-not-done = { $count ->
        [one] 1 pendiente
       *[other] { $count } pendientes
    }
copy-your-drafts = { $count ->
        [one] 1 borrador tuyo
       *[other] { $count } borradores tuyos
    }
copy-line-frozen = Congelada el { $day }
copy-line-open-until = abierta hasta el { $day }
copy-line-open-no-end = abierta sin fin
copy-line-closed = cerrada desde el { $day }
copy-line-deleted = se elimina el { $day }
copy-line-kept = se guarda para siempre
copy-tools = Más sobre esta copia
reading-set-up = Cómo se lee el texto
reading-text-size = Tamaño del texto
reading-text-size-small = Pequeño
reading-text-size-medium = Mediano
reading-text-size-large = Grande
reading-text-size-larger = Más grande
reading-font = Letra
reading-font-sans = Sin serifa
reading-font-serif = Con serifa
reading-line-width = Ancho de línea
reading-line-width-narrow = Estrecho
reading-line-width-medium = Mediano
reading-line-width-wide = Ancho
reading-line-spacing = Interlineado
reading-line-spacing-tight = Junto
reading-line-spacing-normal = Normal
reading-line-spacing-loose = Amplio
reading-set-up-reset = Volver a lo habitual
reading-back = De vuelta donde lo dejaste.
reading-back-in = De vuelta donde lo dejaste, en «{ $section }».
reading-from-the-beginning = Empezar desde el principio
copy-read-percent = { $percent } % leído
copy-read-to-the-end = Leído hasta el final
copy-mark-read = Marcar como leído
copy-mark-not-read = Marcar como no leído
copy-rename = Renombrar…
copy-delete = Eliminar…
copy-rename-title = Renombrar la copia
copy-rename-confirm = Renombrar
copy-extend = Ampliar fechas…
copy-extend-title = Ampliar las fechas
copy-extend-confirm = Ampliar
extend-as-is = Como está
extend-7 = 7 días más
extend-30 = 30 días más
extend-90 = 90 días más
extend-365 = Un año más
copy-delete-title = ¿Eliminar la copia?
copy-delete-told = «{ $name }» se elimina para siempre, con todos sus comentarios. Esto no se puede deshacer.
copy-delete-confirm = Eliminar para siempre
share-copy = Compartir una copia de lectura
share-copy-intro = La copia muestra la obra tal como está ahora. Lo que cambies después no entra en ella.
share-what = Qué compartir
share-whole = Toda la obra
share-sections = Secciones seguidas
share-sections-chosen = { $count ->
        [one] Una sección elegida. Marcar una más lejana incluye las de en medio.
       *[other] { $count } secciones elegidas. Marcar una más lejana incluye las de en medio.
    }
share-sections-none = Marca las secciones que quieres compartir.
share-scenes = Escenas seguidas
share-scenes-chosen = { $count ->
        [one] Una escena elegida. Marcar una más lejana incluye las de en medio.
       *[other] { $count } escenas elegidas. Marcar una más lejana incluye las de en medio.
    }
share-scenes-none = Marca las escenas que quieres compartir.
share-name = Nombre de la copia
share-name-default = Copia de lectura, { $day }
share-open = Abierta a comentarios
share-open-7 = 7 días
share-open-30 = 30 días
share-open-90 = 3 meses
share-open-no-end = Sin fin
share-open-until = Hasta…
share-open-on = Abierta hasta
share-open-hint = Hasta el { $day }. Sus lectores pueden leerla y comentarla hasta entonces.
share-open-hint-no-end = Sin fin. Sus lectores pueden leerla y comentarla mientras se guarde.
share-kept = Se elimina con sus comentarios
share-kept-90 = A los 90 días
share-kept-365 = Al cabo de un año
share-kept-ever = Guardar para siempre
share-kept-until = El…
share-kept-on = Se elimina el
share-kept-hint = El { $day }. Los miembros pueden leerla y leer sus comentarios hasta entonces.
share-kept-hint-ever = Se guarda para siempre, con sus comentarios.
share-cancel = Cancelar
share-make = Hacer la copia
share-step-what = Qué compartes
share-step-how-long = Cuánto tiempo
share-step-who = Quién la lee
share-whole-hint = Todo lo que hay en la obra, tal como está ahora
share-sections-hint = De una sección a otra
share-scenes-hint = De una escena a otra
share-summary-sections = { $count ->
        [one] 1 sección
       *[other] { $count } secciones
    }
share-summary-scenes = { $count ->
        [one] 1 escena
       *[other] { $count } escenas
    }
share-summary = Lo que elegiste
share-row-what = Se comparte
share-row-open = Abierta hasta
share-row-open-no-end = sin fin
share-row-kept = Se elimina el
share-row-kept-ever = nunca, se guarda para siempre
share-row-change = Cambiar
share-known-accounts = Invitados conocidos con cuenta
share-no-mail-addresses = Esta instancia no envía correos, así que no se pueden invitar direcciones. Elige mejor a un invitado conocido por su nombre.
share-make-and-invite = Hacer la copia e invitar a { $count }
share-make-and-invite-nobody-yet = Hacer la copia e invitar
share-then = Qué pasa cuando esté creada
share-now = Compartirla ya con lectores
share-now-hint = Cada persona que nombres recibe su propio enlace. Le llega por correo o por un aviso si tiene cuenta.
share-now-hint-no-mail = Esta instancia no envía correos. Solo puedes elegir invitados conocidos con cuenta. Reciben un aviso.
share-now-unreachable = Esta instancia no envía correos y ningún invitado conocido tiene cuenta. Todavía no se puede invitar a nadie.
share-only-make = Solo hacerla, quiero comentar antes
share-only-make-hint = Todavía no se invita a nadie. Comparte la copia desde su menú cuando tus comentarios estén listos.
share-made-invited = { $count ->
        [one] La copia está hecha y 1 persona está invitada.
       *[other] La copia está hecha y { $count } personas están invitadas.
    }
share-made-not-invited = La copia está hecha, pero las invitaciones no salieron. Invítalas desde el menú de la copia.
this-section = Esta sección
inspector-nothing-yet = Pon el cursor en una escena o un encabezado para verlo aquí.
inspector-section-removed = Esta sección se quitó.
pinned-ideas = Ideas anotadas
pinned-none = Aquí no hay ideas anotadas.
pin-an-idea = Anotar una idea
section-unpin = Quitar { $idea }
drawn-from = Se inspira en
drawn-from-none = Todavía no hay ideas enlazadas.
link-an-idea = Enlazar una idea
unlink-idea = Desenlazar { $idea }
pin-ideas = Anotar ideas
ideas-to-pin = Ideas para anotar
every-idea-pinned = Todas las ideas de este proyecto ya están anotadas en el esquema.
pin-ideas-confirm =
    { $count ->
        [0] Anotar
        [1] Anotar
       *[other] Anotar { $count }
    }
link-ideas = Enlazar ideas
ideas-to-link = Ideas para enlazar
every-idea-linked = Todas las ideas de este proyecto ya están enlazadas.
link-ideas-confirm =
    { $count ->
        [0] Enlazar
        [1] Enlazar
       *[other] Enlazar { $count }
    }
find-an-idea = Buscar una idea
no-idea-matches = Ninguna idea coincide.

refusals = Cambios que no se pudieron aplicar
refusals-told = Estos cambios se guardaron, pero no todas las partes de Weaveling los recibieron. Arregla la causa y vuelve a intentarlo, o confírmalos para silenciar la alarma. Puedes quitar un cambio si su lista se reconstruyó después. La lista ya lo contiene.
refusals-none = No queda nada que mirar.
refusals-list = Cambios rechazados
close = Cerrar
dialog-close = Cerrar el diálogo
refusal-wordless = Un cambio no llegó a todas las partes de Weaveling.
refusal-given-up = Abandonado el { $when }
refusal-details = Detalles
refusal-listener = Receptor
refusal-message = Mensaje
refusal-attempts = Intentos
refusal-reason = Motivo
refusal-retry = Volver a intentar
refusal-too-old = Este cambio tiene más de 30 días y no se vuelve a intentar, porque puede que aquello de lo que trataba ya no exista. Confírmalo para silenciar la alarma.
refusal-acknowledge = Confirmar
alarm-note = Algunos cambios no se pudieron aplicar.
alarm-show = Mostrar
rebuilds = Reconstrucciones
rebuilds-told = Las listas se llevan a partir de lo que pasó. Cuando una lista cambia de forma, se reconstruye desde el principio. Mientras tanto se puede seguir usando.
rebuilds-none = Todavía no se conoce ninguna lista.
rebuilds-running = { $count ->
    [one] Reconstruyendo { $count } lista
   *[other] Reconstruyendo { $count } listas
}
rebuilds-all-up-to-date = { $count ->
    [one] La única lista está al día. No se reconstruye nada.
   *[other] Las { $count } listas están al día. No se reconstruye nada.
}
rebuilds-more-up-to-date = { $count ->
    [one] { $count } lista más está al día
   *[other] { $count } listas más están al día
}
rebuilds-show-them = Mostrarlas
rebuilds-hide-them = Ocultarlas
rebuild = Reconstruir
rebuild-shape = Forma { $shape }
rebuild-shape-changing = Forma { $kept } → { $wanted }
rebuild-running = En curso
rebuild-stuck = Atascada. Nada avanzó en 10 minutos.
rebuild-waiting = Esperando a que { $owner } lo envíe todo de nuevo
rebuild-failures = { $count ->
    [one] Terminada con { $count } fallo
   *[other] Terminada con { $count } fallos
}
rebuild-up-to-date = Al día
rebuild-started-automatically = iniciada sola el { $when }, porque esta versión tiene la forma { $shape }
rebuild-started-by-you = iniciada por ti el { $when }
rebuild-started-by-operator = iniciada el { $when } por una persona que administra
rebuild-progress = { $done } de unas { $about }
rebuild-left = { $minutes ->
    [one] Queda alrededor de un minuto
   *[other] Quedan alrededor de { $minutes } minutos
}
rebuild-failed = { $count ->
    [one] { $count } entrada no se pudo reconstruir
   *[other] { $count } entradas no se pudieron reconstruir
}
rebuilds-feature-projects = Proyectos
rebuilds-feature-scenes = Escenas
rebuilds-feature-ideas = Ideas
rebuilds-feature-boards = Tableros
rebuilds-feature-outline = Esquemas
rebuilds-feature-readings = Copias de lectura
rebuilds-feature-comments = Comentarios
rebuilds-feature-guests = Invitados
rebuilds-feature-invitations = Invitaciones
rebuilds-feature-assets = Imágenes
rebuilds-feature-blocks = Bloqueos
rebuilds-feature-notifications = Notificaciones
rebuilds-feature-members = Miembros
rebuilds-feature-accounts = Cuentas
rebuild-of-project-catalog = La lista de proyectos
rebuild-of-project-restatement = Todos los proyectos, enviados de nuevo cuando se piden
rebuild-of-scene-catalog = La lista de escenas
rebuild-of-idea-catalog = La lista de ideas
rebuild-of-board-catalog = La lista de tableros
rebuild-of-outline-catalog = La lista de esquemas
rebuild-of-reading-copy-catalog = La lista de copias de lectura
rebuild-of-comments-catalog = La lista de comentarios
rebuild-of-watch-catalog = La lista de quién sigue qué
rebuild-of-guest-invitation-catalog = La lista de invitaciones para invitados
rebuild-of-guest-catalog = La lista de invitados que se unieron
rebuild-of-known-project-guest-catalog = Los invitados que conoce cada proyecto
rebuild-of-guest-project-names = Los nombres de proyectos guardados para invitados
rebuild-of-invitation-catalog = La lista de invitaciones
rebuild-of-invitation-project-names = Los nombres de proyectos guardados para invitaciones
rebuild-of-asset-project-names = Los nombres de proyectos guardados para imágenes
rebuild-of-block-project-names = Los nombres de proyectos guardados para bloqueos
rebuild-of-notice-catalog = La lista de avisos
rebuild-of-notification-project-names = Los nombres de proyectos guardados para notificaciones
rebuild-of-member-catalog = La lista de quién puede trabajar en qué proyecto
rebuild-of-member-project-trash = Los proyectos en la papelera guardados para miembros
rebuild-of-account-catalog = La lista de cuentas
rebuild-of-account-project-trash = Los proyectos en la papelera guardados para cuentas
rebuild-waiting-for-projects = Esperando a que todos los proyectos se envíen de nuevo
rebuild-started = iniciada el { $when }
toast-later = Más tarde
toast-undo = Deshacer
toast-open-trash = Abrir la papelera
toast-redo = Rehacer
undone-in-scene = Deshecho: un cambio en «{ $scene }».
undone-in-scene-unnamed = Deshecho: un cambio en una escena.
redone-in-scene = Rehecho: un cambio en «{ $scene }».
redone-in-scene-unnamed = Rehecho: un cambio en una escena.
undo-scene-gone = Ese cambio estaba en una escena que ya no existe. Por eso no se deshizo.
redo-scene-gone = Ese cambio estaba en una escena que ya no existe. Por eso no se rehízo.
undone-moved = { $shape ->
    [named] Deshecho: movida «{ $scene }».
    [unnamed] Deshecho: movida una escena.
   *[several] Deshecho: movidas { $count } escenas.
}
redone-moved = { $shape ->
    [named] Rehecho: movida «{ $scene }».
    [unnamed] Rehecho: movida una escena.
   *[several] Rehecho: movidas { $count } escenas.
}
undo-moved-since = { $shape ->
    [named] «{ $scene }» se movió mientras tanto. Por eso no se deshizo ese paso.
    [unnamed] La escena se movió mientras tanto. Por eso no se deshizo ese paso.
   *[several] Las escenas se movieron mientras tanto. Por eso no se deshizo ese paso.
}
redo-moved-since = { $shape ->
    [named] «{ $scene }» se movió mientras tanto. Por eso no se rehízo ese paso.
    [unnamed] La escena se movió mientras tanto. Por eso no se rehízo ese paso.
   *[several] Las escenas se movieron mientras tanto. Por eso no se rehízo ese paso.
}
undone-section = { $kind ->
    [added] Deshecho: añadida «{ $section }».
    [nested] Deshecho: «{ $section }» anidada.
    [lifted] Deshecho: «{ $section }» subida de nivel.
   *[renamed] Deshecho: renombrada de nuevo a «{ $section }».
}
redone-section = { $kind ->
    [added] Rehecho: añadida «{ $section }».
    [nested] Rehecho: «{ $section }» anidada.
    [lifted] Rehecho: «{ $section }» subida de nivel.
   *[renamed] Rehecho: renombrada a «{ $section }».
}
undo-section-since = { $kind ->
    [filled] Mientras tanto se puso algo en «{ $section }». Por eso no se deshizo ese paso.
    [renamed] «{ $section }» se renombró mientras tanto. Por eso no se deshizo ese paso.
   *[moved] «{ $section }» se movió mientras tanto. Por eso no se deshizo ese paso.
}
redo-section-since = { $kind ->
    [renamed] «{ $section }» se renombró mientras tanto. Por eso no se rehízo ese paso.
   *[moved] «{ $section }» se movió mientras tanto. Por eso no se rehízo ese paso.
}
undo-section-gone = Ese cambio estaba en una sección que ya no existe. Por eso no se deshizo.
redo-section-gone = Ese cambio estaba en una sección que ya no existe. Por eso no se rehízo.
redo-added-since = El lugar de esa sección ya no existe. Por eso no se rehízo ese paso.
undone-removed = { $shape ->
    [named] Deshecho: eliminada «{ $section }».
    [sections] Deshecho: eliminadas { $count } secciones.
   *[chosen] Deshecho: eliminado lo elegido.
}
redone-removed = { $shape ->
    [named] Rehecho: eliminada «{ $section }».
    [sections] Rehecho: eliminadas { $count } secciones.
   *[chosen] Rehecho: eliminado lo elegido.
}
undo-removed-since = Algo ahí cambió mientras tanto. Por eso no se deshizo ese paso.
redo-removed-since = Algo ahí cambió mientras tanto. Por eso no se rehízo ese paso.
undone-trashed = { $shape ->
    [named] Deshecho: eliminada «{ $scene }».
    [unnamed] Deshecho: eliminada una escena.
   *[several] Deshecho: eliminadas { $count } escenas.
}
redone-trashed = { $shape ->
    [named] Rehecho: eliminada «{ $scene }».
    [unnamed] Rehecho: eliminada una escena.
   *[several] Rehecho: eliminadas { $count } escenas.
}
undo-trashed-since = { $shape ->
    [named] «{ $scene }» ya no está en la papelera. Por eso no se deshizo ese paso.
    [unnamed] La escena ya no está en la papelera. Por eso no se deshizo ese paso.
   *[several] Las escenas ya no están en la papelera. Por eso no se deshizo ese paso.
}
redo-trashed-since = { $shape ->
    [named] «{ $scene }» se eliminó mientras tanto. Por eso no se rehízo ese paso.
    [unnamed] La escena se eliminó mientras tanto. Por eso no se rehízo ese paso.
   *[several] Las escenas se eliminaron mientras tanto. Por eso no se rehízo ese paso.
}
scene-trashed = «{ $scene }» está en la papelera. Puedes restaurarla allí durante 30 días.
scene-trashed-unnamed = La escena está en la papelera. Puedes restaurarla allí durante 30 días.
scene-being-written = { $who } está escribiendo en esta escena ahora mismo. Puedes eliminarla después.
scene-being-written-unnamed = Otra persona está escribiendo en esta escena ahora mismo. Puedes eliminarla después.
idea-delete = Eliminar la idea
comments-trashed = El comentario está en la papelera. Puedes restaurarlo allí durante 30 días.
comments-reply-trashed = La respuesta está en la papelera. Puedes restaurarla allí durante 30 días.
comments-restore-refused = No se pudo recuperar el comentario. Restáuralo desde la papelera.
idea-trashed = «{ $idea }» está en la papelera. Puedes restaurarla allí durante 30 días.
idea-trashed-unnamed = La idea está en la papelera. Puedes restaurarla allí durante 30 días.
scenes-trashed = { $count ->
        [one] 1 escena está en la papelera. Puedes restaurarla allí durante 30 días.
       *[other] { $count } escenas están en la papelera. Puedes restaurarlas allí durante 30 días.
    }
updated-note = Weaveling se ha actualizado.
updated-reload = Recargar
updated-view-hint = Esta pestaña aún usa la versión anterior. Recarga la página para abrir esta vista.
refusals-refused-by = Rechazados por
refusals-every-listener = Todos los receptores · { $count }
refusals-shown = Qué mostrar
refusals-not-acknowledged = Sin confirmar
refusals-all = Todos
refusals-matching = { $count } rechazados en total.
refusals-matching-by = { $count } rechazados por { $listener }.
refusals-too-old = { $count ->
        [one] Uno es demasiado antiguo para volver a intentarlo.
       *[other] { $count } son demasiado antiguos para volver a intentarlo.
    }
refusals-try-all = Volver a intentar los { $count }
refusals-showing = Se muestran { $shown } de { $count }
refusals-more = Mostrar 20 más
refusals-settled = { $count ->
    [one] { $count } ya no hace falta.
   *[other] { $count } ya no hacen falta.
}
refusals-settled-why = Su lista se reconstruyó después de que se abandonaran. Ya contiene estos cambios. Por eso puedes quitarlos sin riesgo.
refusals-let-go-all = Quitar los { $count }
refusal-rebuilt-since = la lista se reconstruyó después y ya contiene este cambio
refusal-let-go = Quitar
refusals-try-all-asked = { $count ->
        [one] ¿Volver a intentar un cambio?
       *[other] ¿Volver a intentar { $count } cambios?
    }
refusals-try-all-by = Vuelven a { $listener }, el más antiguo primero. Si rechaza alguno otra vez, vuelve aquí tras cinco intentos más.
refusals-try-all-each = Cada uno vuelve al receptor que lo rechazó, el más antiguo primero. Si alguno se rechaza otra vez, vuelve aquí tras cinco intentos más.
refusals-try-all-too-old = { $count ->
        [one] Uno es demasiado antiguo para volver a intentarlo. Sigue en la lista hasta que lo confirmes.
       *[other] { $count } son demasiado antiguos para volver a intentarlo. Siguen en la lista hasta que los confirmes.
    }
refusal-by-accept-taken-up-invitation = Alguien aceptó una invitación, pero sigue apareciendo como abierta. No se añadió a nadie al proyecto de la invitación.
refusal-by-accounts-remember-trashed-projects = La función de cuentas no supo que un proyecto se movió a la papelera, se restauró o se eliminó. Puede que alguien acepte una invitación al proyecto mientras está en la papelera. O puede que una invitación no funcione después de restaurarlo.
refusal-by-appearances-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de apariciones. Puede que se muestre a las personas equivocadas dónde aparecen las ideas del proyecto.
refusal-by-appearances-remember-standing = La función de apariciones no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que se muestre dónde aparecen sus ideas mientras está en la papelera, o que no se muestre después de restaurarlo.
refusal-by-assets-let-guests-see = Un invitado que se unió no llegó a la función de imágenes. No puede ver las imágenes de la copia de lectura a la que se unió.
refusal-by-assets-remember-operators = Un cambio en quién opera esta instancia de Weaveling no llegó a la función de imágenes. Puede que alguien que ya no es operador aún fije límites de almacenamiento. O que un operador nuevo no pueda fijarlos.
refusal-by-keep-refusals = Un cambio rechazado no se pudo guardar aquí. Se vuelve a intentar hasta que se guarde.
refusal-by-refusals-remember-operators = Un cambio en quién opera esta instancia de Weaveling no llegó a la parte de cambios rechazados. Puede que alguien que ya no es operador aún los vea. O que un operador nuevo no los vea.
refusal-by-refusals-remember-rebuilds = Una reconstrucción terminada de una lista no llegó a la parte de cambios rechazados. Los cambios que la reconstrucción hizo innecesarios no se muestran como resueltos. Por eso no puedes quitarlos.
refusal-by-keep-list-rebuilds = No se pudo guardar aquí cómo va la reconstrucción de una lista. En Reconstrucciones puede verse un estado antiguo de la lista hasta que vuelva a cambiar. Vuelve a intentarlo.
refusal-by-rebuilds-remember-operators = Un cambio en quién opera esta instancia de Weaveling no llegó a la parte de listas reconstruidas. Puede que alguien que ya no es operador aún las vea. O que un operador nuevo no las vea.
refusal-by-assets-remember-people = El registro o la eliminación de una cuenta no llegó a la función de imágenes. Puede que el resumen de almacenamiento no muestre el nombre y la dirección de la cuenta, o que aún muestre una cuenta eliminada.
refusal-by-assets-remember-pictures = La nueva foto de una cuenta, o que la quitó, no llegó a la función de imágenes. Puede que la imagen siga protegida contra el borrado, o que no se borre aunque se pidió.
refusal-by-assets-remember-project-names = El nuevo nombre de un proyecto o su eliminación no llegó a la función de imágenes. Puede que el resumen de almacenamiento muestre un nombre antiguo, o que aún muestre un proyecto eliminado.
refusal-by-assets-remember-reading-copy-images = Qué imágenes muestra una copia de lectura no llegó a la función de imágenes. Puede que una imagen siga protegida contra el borrado aunque ninguna copia la muestre, o que no esté protegida aunque una copia la muestre.
refusal-by-assets-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de imágenes. Puede que las personas equivocadas vean o suban las imágenes del proyecto. Lo mismo vale para ver las imágenes propias de una cuenta.
refusal-by-assets-remember-scene-images = Qué imágenes muestra una escena no llegó a la función de imágenes. Puede que una imagen siga protegida contra el borrado aunque ninguna escena la muestre, o que no esté protegida aunque una escena la muestre.
refusal-by-assets-remember-standing = La función de imágenes no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que sus imágenes se muestren mientras está en la papelera, o que no se muestren después de restaurarlo.
refusal-by-assets-sweep-deleted-owner = Las imágenes de un proyecto o una cuenta eliminados no se borraron. Siguen ocupando almacenamiento.
refusal-by-blocks-block-projects-for-addresses = Una dirección pidió a un proyecto que no la volviera a invitar, y la función de bloqueos no se enteró. Puede que el proyecto vuelva a invitar a esa dirección.
refusal-by-blocks-forget-deleted-accounts = La eliminación de una cuenta no llegó a la función de bloqueos. Sus bloqueos conservan su ID, y el resumen cifrado de su dirección sigue conocido.
refusal-by-blocks-remember-account-addresses = Una cuenta se registró, y la función de bloqueos no supo su dirección. Lo que bloqueó su dirección sigue siendo de la dirección y aún deja fuera a sus proyectos. Pero la cuenta no lo encuentra en Bloqueados.
refusal-by-blocks-remember-projects = La creación, el nuevo nombre o la eliminación de un proyecto no llegó a la función de bloqueos. Puede que el proyecto aún no se pueda bloquear, que muestre un nombre antiguo entre los bloqueos, o que siga bloqueado después de eliminarse.
refusal-by-boards-remember-deleted-projects = La función de tableros no supo que un proyecto se eliminó. Así que aún se podría abrir un tablero de ese proyecto.
refusal-by-boards-remember-projects-of-ideas = La función de tableros no supo a qué proyecto pertenece una idea nueva. Así que el tablero de otro proyecto podría fijar esta idea.
refusal-by-boards-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de tableros. Puede que las personas equivocadas vean los tableros del proyecto o fijen ideas en ellos.
refusal-by-boards-remember-standing = La función de tableros no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que sus tableros se muestren o cambien mientras está en la papelera, o que no después de restaurarlo.
refusal-by-broadcast-board-changes = Un cambio no se envió a las personas que lo tienen abierto.
refusal-by-broadcast-idea-changes = Un cambio en una idea no se envió a las personas que tienen su proyecto abierto.
refusal-by-broadcast-membership-changes = Un cambio no se envió a las personas que lo tienen abierto.
refusal-by-broadcast-outline-changes = Un cambio no se envió a las personas que lo tienen abierto.
refusal-by-broadcast-project-changes = Un cambio no se envió a las personas que lo tienen abierto.
refusal-by-catalogue-account = Un cambio en una cuenta no llegó a la lista de cuentas.
refusal-by-catalogue-board = Un tablero no llegó a la lista de tableros.
refusal-by-catalogue-comments = Un comentario se escribió, cambió, eliminó o borró, pero las listas de comentarios no lo muestran.
refusal-by-catalogue-guest = Un invitado se unió, se le reenvió su propio enlace, se le cambió el nombre, se le cerró el acceso o se le volvió a dejar entrar, pero la lista de invitados que se unieron no lo muestra. Puede que no entre con su propio enlace, que el antiguo aún le deje entrar, que aparezca con el nombre anterior, o como con acceso o sin acceso cuando ya no es así.
refusal-by-catalogue-guest-invitation = Una invitación para invitados se emitió, se usó para unirse o se retiró, pero la lista de invitaciones de una copia no lo muestra.
refusal-by-catalogue-idea = Un cambio en una idea no llegó a la lista de ideas.
refusal-by-catalogue-invitation = Un cambio en una invitación no llegó a la lista de invitaciones de los operadores.
refusal-by-catalogue-known-project-guest = Un invitado conocido de un proyecto se unió, dio su consentimiento, fue contactado o cambió de nombre, se fue o fue olvidado, pero la lista de invitados conocidos del proyecto no lo muestra. Puede que aparezca con un nombre antiguo, en el orden equivocado, o que se olvide demasiado pronto o demasiado tarde.
refusal-by-catalogue-members = Un cambio en los miembros de un proyecto no llegó a la lista de quién puede trabajar en qué proyecto.
refusal-by-catalogue-notice = Un aviso creado, descartado o intentado por un canal no llegó a la lista de avisos de la cuenta.
refusal-by-catalogue-outline = Un esquema no llegó a la lista de esquemas.
refusal-by-catalogue-project = Un cambio en un proyecto no llegó a tu lista de proyectos.
refusal-by-catalogue-reading-copy = Una copia de lectura no llegó a la lista de copias de un proyecto. Puede que falte en la lista, que muestre un nombre o fechas antiguos, o que siga en la lista después de eliminarse.
refusal-by-catalogue-scene = El nombre de una escena en el esquema no se actualizó.
refusal-by-start-project-rebuilds = Se pidió reconstruir las listas con datos de proyectos, pero no empezó. Vuelve a intentarlo.
refusal-by-start-scene-rebuilds = Se pidió reconstruir una lista de escenas, pero no empezó. Vuelve a intentarlo.
refusal-by-start-idea-rebuilds = Se pidió reconstruir la lista de ideas, pero no empezó. Vuelve a intentarlo.
refusal-by-start-board-rebuilds = Se pidió reconstruir la lista de tableros, pero no empezó. Vuelve a intentarlo.
refusal-by-start-outline-rebuilds = Se pidió reconstruir la lista de esquemas, pero no empezó. Vuelve a intentarlo.
refusal-by-start-reading-rebuilds = Se pidió reconstruir la lista de copias de lectura, pero no empezó. Vuelve a intentarlo.
refusal-by-start-comments-rebuilds = Se pidió reconstruir las listas de comentarios y la lista de quién sigue qué, pero no empezó. Vuelve a intentarlo.
refusal-by-start-guest-rebuilds = Se pidió reconstruir una lista de la función de invitados, pero no empezó. Vuelve a intentarlo.
refusal-by-finish-guest-rebuilds = Todos los proyectos se enviaron de nuevo, pero los nombres de proyectos de la función de invitados no quedaron marcados como reconstruidos. Vuelve a intentarlo.
refusal-by-start-invitation-rebuilds = Se pidió reconstruir una lista de la función de invitaciones, pero no empezó. Vuelve a intentarlo.
refusal-by-finish-invitation-rebuilds = Todos los proyectos se enviaron de nuevo, pero los nombres de proyectos de la función de invitaciones no quedaron marcados como reconstruidos. Vuelve a intentarlo.
refusal-by-start-asset-rebuilds = Se pidió reconstruir los nombres de proyectos de la función de imágenes, pero no empezó. Vuelve a intentarlo.
refusal-by-finish-asset-rebuilds = Todos los proyectos se enviaron de nuevo, pero los nombres de proyectos de la función de imágenes no quedaron marcados como reconstruidos. Vuelve a intentarlo.
refusal-by-start-block-rebuilds = Se pidió reconstruir los nombres de proyectos de la función de bloqueos, pero no empezó. Vuelve a intentarlo.
refusal-by-finish-block-rebuilds = Todos los proyectos se enviaron de nuevo, pero los nombres de proyectos de la función de bloqueos no quedaron marcados como reconstruidos. Vuelve a intentarlo.
refusal-by-start-notification-rebuilds = Se pidió reconstruir una lista de la función de notificaciones, pero no empezó. Vuelve a intentarlo.
refusal-by-finish-notification-rebuilds = Todos los proyectos se enviaron de nuevo, pero los nombres de proyectos de la función de notificaciones no quedaron marcados como reconstruidos. Vuelve a intentarlo.
refusal-by-start-member-rebuilds = Se pidió reconstruir una lista de la función de miembros, pero no empezó. Vuelve a intentarlo.
refusal-by-finish-member-rebuilds = Todos los proyectos se enviaron de nuevo, pero los proyectos en la papelera de la función de miembros no quedaron marcados como reconstruidos. Vuelve a intentarlo.
refusal-by-start-account-rebuilds = Se pidió reconstruir una lista de la función de cuentas, pero no empezó. Vuelve a intentarlo.
refusal-by-finish-account-rebuilds = Todos los proyectos se enviaron de nuevo, pero los proyectos en la papelera de la función de cuentas no quedaron marcados como reconstruidos. Vuelve a intentarlo.
refusal-by-catalogue-watches = Alguien empezó o dejó de seguir algo, pero la lista de quién sigue qué no lo muestra.
refusal-by-decline-invitation = Se rechazó una invitación, pero sigue apareciendo como abierta. O la rechazó la persona invitada, o ya no hacía falta porque la dirección ya tiene cuenta.
refusal-by-delete-abandoned-project = Un proyecto ya no tiene miembros, porque se eliminó la cuenta de su último miembro. Pero el proyecto no se eliminó. Él y su contenido siguen guardados, aunque nadie puede usarlos.
refusal-by-delete-reading-copies-of-deleted-project = Las copias de lectura de un proyecto eliminado no se eliminaron. Siguen guardadas hasta el día de eliminación de cada una, o para siempre.
refusal-by-delete-scenes-of-deleted-project = Las escenas de un proyecto eliminado no se quitaron. Puede que aún se creen escenas nuevas en ese proyecto.
refusal-by-detach-deleted-scene = Una escena eliminada no se pudo sacar del esquema.
refusal-by-detach-deleted-idea = Una idea eliminada no se pudo sacar del esquema.
refusal-by-detach-everywhere = Una idea eliminada o una escena eliminada no se pudo sacar del esquema.
refusal-by-detach-gone-attachments = Una idea eliminada o una escena eliminada no se pudo sacar del esquema.
refusal-by-disband-members-of-deleted-project = Los miembros de un proyecto eliminado no se quitaron de él. Puede que sus propietarios aún inviten a gente a él.
refusal-by-discard-boards-of-deleted-project = El tablero de un proyecto eliminado no se quitó.
refusal-by-delete-ideas-of-deleted-project = Las ideas de un proyecto eliminado no se quitaron.
refusal-by-discard-outlines-of-deleted-project = El esquema de un proyecto eliminado no se quitó.
refusal-by-comments-drop-drafts-of-deleted-account = Los borradores de una cuenta eliminada no se descartaron. Sus palabras siguen guardadas, aunque ya nadie puede enviarlos ni encontrarlos.
refusal-by-comments-drop-drafts-of-guests-gone = El cierre de acceso de un invitado se hizo firme, o fue olvidado, pero la función de comentarios no se enteró. Los borradores que dejó en la copia a la que se unió se conservan, aunque nadie los verá nunca.
refusal-by-comments-erase-comments-of-deleted-account = Quien tenía una cuenta eliminada pidió que se borraran sus comentarios, pero no se borraron. Lo que dejó aún dice lo que escribió, sin su nombre.
refusal-by-comments-erase-comments-of-guests-forgotten = Un invitado fue olvidado y pidió que se borraran sus comentarios, pero la función de comentarios no se enteró. Lo que dejó aún dice lo que escribió, sin su nombre.
refusal-by-comments-erase-orphaned = Un comentario sobre una copia o un comentario eliminados no se borró. Sus palabras siguen guardadas, aunque ya nadie puede encontrarlo.
refusal-by-comments-settle-left-by-writer-gone = Un comentario de alguien que se fue no se resolvió como pidió. Sus palabras o su nombre pueden seguir guardados.
refusal-by-comments-let-guests-in = Un invitado que se unió no llegó a la función de comentarios. Puede que no pueda comentar la copia de lectura a la que se unió.
refusal-by-comments-remember-account-names = El registro o la eliminación de una cuenta no llegó a la función de comentarios. Puede que sus comentarios no digan quién los dejó, o que aún nombren una cuenta eliminada.
refusal-by-comments-keep-outlines = El esquema de una obra no llegó a la función de comentarios. Puede que la vista de comentarios limite una sección a lo que contenía antes.
refusal-by-comments-remember-guest-names = Un invitado que se unió, cambió de nombre o fue olvidado no llegó a la función de comentarios. Sus comentarios no llevan nombre, llevan el nombre anterior, o aún el de un invitado olvidado.
refusal-by-comments-remember-known-project-guests = Un invitado conocido de un proyecto se unió, dio su consentimiento, se fue o fue olvidado, pero la función de comentarios no se enteró. Puede que se ofrezca mencionar a un invitado aunque retiró su consentimiento, o que no se ofrezca aunque lo dio.
refusal-by-comments-remember-reading-copies = Una copia de lectura creada, prolongada o eliminada no llegó a la función de comentarios. Puede que sus comentarios falten en los comentarios de su proyecto, que aún se dejen después de cerrarse la copia, o que se rechacen mientras está abierta.
refusal-by-comments-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de comentarios. Puede que las personas equivocadas vean los comentarios del proyecto, los marquen como hechos o los eliminen.
refusal-by-comments-remember-standing = La función de comentarios no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que sus comentarios se muestren mientras está en la papelera, o que no se muestren después de restaurarlo.
refusal-by-comments-stop-watching-deleted-threads = Se eliminó un comentario, pero algunas personas aún siguen su conversación, aunque ya no se les avisa de nada sobre ella.
refusal-by-comments-stop-watching-of-members-gone = Un miembro dejó un proyecto o fue quitado de él, pero aún sigue sus copias de lectura.
refusal-by-comments-sweep-deleted-reading-copy = Los comentarios de una copia de lectura eliminada no se eliminaron. Sus palabras siguen guardadas, aunque ya nadie puede encontrarlas.
refusal-by-comments-watch-reading-copies-made = Se creó una copia de lectura, pero quien la creó no la sigue, y no se le avisa de los comentarios que se dejan en ella.
refusal-by-comments-watch-threads-written-in = Se dejó un comentario o una respuesta, pero quien lo dejó no sigue su conversación, y no se le avisa de las respuestas.
refusal-by-follow-assets-for-appearances = La función de apariciones no supo que se subió o eliminó una imagen. Así que puede que se muestre mal dónde aparece.
refusal-by-forget-appearances-of-deleted-project = Los lugares donde aparecían las ideas de un proyecto eliminado no se quitaron. Siguen guardados.
refusal-by-forget-appearances-of-deleted-idea = Una idea eliminada sigue apareciendo en los lugares donde aparecía.
refusal-by-forget-blocks-of-the-gone = Los bloqueos de un proyecto eliminado o de una cuenta eliminada no se olvidaron. Siguen en la lista y conservan el ID de la cuenta.
refusal-by-forget-notices-of-deleted-account = Los avisos de una cuenta eliminada no se eliminaron. Ellos y el nombre de la cuenta siguen guardados hasta que los avisos se eliminen por antiguos.
refusal-by-forget-notices-of-deleted-comments = Los avisos sobre un comentario eliminado o borrado no se eliminaron. Siguen en la campana hasta que se descarten o se eliminen por antiguos.
refusal-by-forget-notices-of-ended-guest-invitation = Los avisos sobre un enlace usado, retirado o eliminado no se eliminaron. Siguen en la campana hasta que se descarten o se eliminen por antiguos.
refusal-by-forget-notices-of-ended-invitation = Los avisos sobre una invitación aceptada, retirada, rechazada o caducada no se eliminaron. Siguen ahí hasta que se descarten o se eliminen por antiguos.
refusal-by-forget-notices-of-forgotten-guest = Un invitado pidió que lo olvidaran, pero los avisos guardados para él no se eliminaron. Se eliminan cuando son antiguos.
refusal-by-found-members-of-started-project = Quien creó un proyecto no pasó a ser su propietario. Puede que no pueda acceder al proyecto.
refusal-by-guests-contact-known-project-guests = Se invitó a una dirección, pero el invitado conocido del proyecto con esa dirección no se marcó como contactado. Puede que se olvide demasiado pronto.
refusal-by-guests-remember-account-names = El registro o la eliminación de una cuenta no llegó a la función de invitados. Puede que sus enlaces no digan quién los comparte, o que aún nombren una cuenta eliminada.
refusal-by-guests-remember-mail-blocks = Un bloqueo creado, levantado u olvidado no llegó a la función de invitados. Puede que una dirección que bloquea el correo de la instancia reciba por correo el propio enlace de un invitado al unirse. O que una que lo vuelve a permitir no lo reciba.
refusal-by-guests-remember-project-names = El nombre de un proyecto o su eliminación no llegó a la función de invitados. Puede que lo compartido con una cuenta no muestre el nombre de su obra, o que muestre uno antiguo.
refusal-by-guests-remember-reading-copies = Una copia de lectura creada, renombrada, prolongada o eliminada no llegó a la función de invitados. Puede que no se pueda compartir por enlaces, que se comparta con un nombre antiguo o después de cerrarse, o que queden enlaces de una copia eliminada.
refusal-by-guests-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de invitados. Puede que las personas equivocadas vean o cambien los enlaces a las copias de lectura del proyecto.
refusal-by-guests-remember-standing = La función de invitados no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que sus copias de lectura se compartan por enlaces mientras está en la papelera, o que no después de restaurarlo.
refusal-by-guests-rename-known-project-guests = Un invitado cambió de nombre, pero el nombre con el que lo conoce su proyecto no. Los propietarios y autores lo encuentran con el nombre anterior entre quienes pueden volver a invitar.
refusal-by-guests-send-pending-invitations = Las personas invitadas a una copia de lectura recién creada no se invitaron cuando la función de invitados se enteró de ella. No reciben enlace y se descartan al cabo de una hora.
refusal-by-guests-tell-mentioned-guests = Un comentario mencionó a invitados, pero la función de invitados no se enteró. No reciben ningún correo sobre ello.
refusal-by-guests-withdraw-links-of-members-gone = Un miembro dejó un proyecto o fue quitado de él, pero la función de invitados no se enteró. Los enlaces que compartió a sus copias de lectura aún dejan unirse a invitados.
refusal-by-ideas-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de ideas. Puede que las personas equivocadas vean, apunten o cambien las ideas del proyecto.
refusal-by-ideas-remember-standing = La función de ideas no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que sus ideas se muestren o cambien mientras está en la papelera, o que no después de restaurarlo.
refusal-by-index-attachments = Un cambio en un esquema no se registró en la lista de lo que contiene cada esquema.
refusal-by-index-outline-appearances = No se actualizó dónde aparece una idea en el esquema.
refusal-by-index-pinned-ideas = Una idea se fijó en un tablero o se quitó de él, pero no se registró en la lista de qué ideas contiene cada tablero.
refusal-by-index-scene-appearances = No se actualizó dónde aparece una idea o una imagen en tus escenas.
refusal-by-invitations-forget-deleted-account = La función de invitaciones aún guarda el nombre y la dirección de una cuenta eliminada.
refusal-by-invitations-remember-blocks = Un bloqueo creado, levantado u olvidado no llegó a la función de invitaciones. Puede que una cuenta vea una invitación de un proyecto que bloqueó, o que no vea una de un proyecto que volvió a permitir.
refusal-by-invitations-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de invitaciones. Puede que las personas equivocadas inviten a otras al proyecto o vean sus invitaciones.
refusal-by-invitations-remember-standing = La función de invitaciones no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que se invite a gente mientras está en la papelera, o que no se pueda después de restaurarlo.
refusal-by-invitations-remember-who-signed-up = La función de invitaciones no supo de un registro nuevo. Las invitaciones enviadas a la dirección de esta persona, o enviadas por ella, no pueden mostrar de quién son.
refusal-by-join-by-accepted-invitation = Alguien aceptó una invitación a un proyecto, pero no se le añadió. No puede acceder al proyecto.
refusal-by-keep-invitation-tickets = Una invitación nueva o cambiada no llegó a la función de cuentas. Puede que su enlace no deje registrarse a la dirección invitada. O que el enlace aún funcione después de retirar o rechazar la invitación.
refusal-by-keep-word-counts = No se actualizó el recuento de palabras de una escena.
refusal-by-let-go-of-deleted-account = Una cuenta eliminada no se quitó de sus proyectos. Sigue apareciendo como miembro, quizá incluso como último propietario de un proyecto. Su nombre y su dirección siguen guardados.
refusal-by-let-go-of-deleted-idea-everywhere = Una idea eliminada no se pudo quitar de un tablero.
refusal-by-let-go-of-gone-ideas = Una idea eliminada no se pudo quitar de un tablero.
refusal-by-list-the-trash = La lista de la papelera no supo que una idea, una escena o un comentario se eliminó, se restauró o se eliminó para siempre. Puede que la papelera de un proyecto muestre cosas equivocadas.
refusal-by-mail-notice = Un aviso que llega por correo ni se envió ni se registró como no enviado.
refusal-by-members-remember-trashed-projects = La función de miembros no supo que un proyecto se movió a la papelera o se restauró. Así que las reglas de quién puede leer y cambiar el proyecto pueden ser incorrectas.
refusal-by-note-comments-given = Se dejaron comentarios en una copia de lectura, pero quien la sigue no recibió ningún aviso.
refusal-by-note-guest-mentioned = Se mencionó a un invitado en un comentario, pero no recibió ningún correo.
refusal-by-note-invited = Se emitió una invitación, pero su dirección no recibió ningún aviso.
refusal-by-note-mentioned = Se mencionó a alguien en un comentario, pero no recibió ningún aviso.
refusal-by-note-role-changed = Se cambió el rol de alguien en un proyecto, pero no recibió ningún aviso.
refusal-by-note-shared-with-you = Se compartió algo con una cuenta a través de su dirección, pero no recibió ningún aviso.
refusal-by-notifications-remember-blocks = Un bloqueo creado, levantado u olvidado no llegó a la función de notificaciones. Puede que un proyecto bloqueado invite a alguien, o que no se entere de uno que volvió a permitir.
refusal-by-notifications-remember-languages = La función de notificaciones no supo qué idioma habla una cuenta. Puede que sus correos salgan en otro idioma.
refusal-by-notifications-remember-project-names = El nuevo nombre de un proyecto o su eliminación no llegó a la función de notificaciones. Puede que un aviso muestre un nombre de proyecto equivocado, o que siga en la lista después de eliminarse el proyecto.
refusal-by-notifications-remember-who-signed-up = La función de notificaciones no supo de un registro nuevo. Un aviso no puede mostrar el nombre de esta persona.
refusal-by-outline-remember-deleted-projects = La función de esquema no supo que un proyecto se eliminó. Así que aún se podría abrir un esquema de ese proyecto.
refusal-by-outline-remember-projects-of-ideas = La función de esquema no supo a qué proyecto pertenece una idea nueva. Así que el esquema de otro proyecto podría incluirla.
refusal-by-outline-remember-projects-of-scenes = La función de esquema no supo a qué proyecto pertenece una escena nueva. Así que el esquema de otro proyecto podría incluirla.
refusal-by-outline-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de esquema. Puede que las personas equivocadas lean o cambien el esquema del proyecto.
refusal-by-outline-remember-standing = La función de esquema no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que su esquema se muestre mientras está en la papelera, o que no se muestre después de restaurarlo.
refusal-by-projects-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de proyectos. Puede que las personas equivocadas vean, cambien, muevan a la papelera o restauren el proyecto.
refusal-by-projects-remember-standing = La función de proyectos no actualizó quién puede hacer qué en un proyecto después de crearse, moverse a la papelera, restaurarse o eliminarse. Puede que el proyecto se lea o cambie mientras está en la papelera, o que no después de restaurarlo.
refusal-by-readings-keep-work-languages = Los detalles de un proyecto no llegaron a la función de lectura. Puede que la obra y las copias que se creen a partir de ahora lleven el idioma antiguo de la obra.
refusal-by-readings-keep-work-titles = El nombre de un proyecto o su eliminación no llegó a la función de lectura. Puede que la obra muestre el nombre antiguo del proyecto, o que siga ahí después de eliminarse el proyecto.
refusal-by-readings-keep-outlines = El esquema de una obra no llegó a la función de lectura. Puede que la obra muestre sus secciones como estaban antes.
refusal-by-readings-keep-scene-texts = El texto de una escena no llegó a la función de lectura. Puede que la obra lo muestre como estaba antes.
refusal-by-readings-let-guests-read = Un invitado que se unió no llegó a la función de lectura. No puede leer la copia de lectura a la que se unió.
refusal-by-readings-remember-account-names = El registro o la eliminación de una cuenta no llegó a la función de lectura. Puede que sus copias de lectura no digan quién las hizo, o que aún nombren una cuenta eliminada.
refusal-by-readings-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de lectura. Puede que se muestre la obra del proyecto a las personas equivocadas.
refusal-by-readings-remember-standing = La función de lectura no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que su obra se muestre mientras está en la papelera, o que no se muestre después de restaurarlo.
refusal-by-readings-forget-makers-of-deleted-accounts = La función de lectura no supo que una cuenta se eliminó. Sus copias de lectura la siguen nombrando como su autora.
refusal-by-readings-sweep-copies-of-deleted-project = La función de lectura no supo que un proyecto se eliminó. Sus copias de lectura siguen guardadas hasta el día de eliminación de cada una, o para siempre.
refusal-by-remember-pictures = La función de miembros no supo que una cuenta cambió o quitó su foto. Las listas de miembros muestran la foto antigua, o la inicial, de esa cuenta.
refusal-by-remember-project-members = Un cambio en los miembros de un proyecto no llegó a la función de cuentas. Puede que se elimine una cuenta que aún es la última propietaria de un proyecto con otros miembros. O que se impida eliminar una cuenta aunque no lo sea.
refusal-by-remember-project-names = El nuevo nombre de un proyecto o su eliminación no llegó a la función de invitaciones. Puede que una invitación a este proyecto muestre un nombre equivocado.
refusal-by-remember-project-of-idea = La función de apariciones no supo a qué proyecto pertenece una idea nueva. Así que no se muestran los lugares donde aparece esta idea.
refusal-by-remember-who-is-leaving = La función de miembros no supo que una cuenta pidió eliminarse, o que lo canceló. Puede que los roles de la cuenta aún se cambien aunque deberían estar congelados. O que sigan congelados aunque no deberían.
refusal-by-remember-who-signed-up = La función de miembros no supo el nombre de alguien que se registró. Los proyectos a los que se une lo muestran sin nombre.
refusal-by-restyle-quotation-marks-of-project = No todas las comillas de una obra se cambiaron a su nuevo estilo.
refusal-by-scenes-remember-projects-of-ideas = La función de escenas no supo a qué proyecto pertenece una idea nueva. Así que una escena de otro proyecto podría enlazar esta idea.
refusal-by-scenes-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de escenas. Puede que las personas equivocadas lean o escriban las escenas del proyecto, o las editen juntas en directo.
refusal-by-scenes-remember-standing = La función de escenas no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que sus escenas se muestren mientras está en la papelera, o que no se muestren después de restaurarlo.
refusal-by-statistics-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de estadísticas. Puede que se muestren los recuentos de palabras del proyecto a las personas equivocadas.
refusal-by-statistics-remember-standing = La función de estadísticas no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que sus recuentos de palabras se muestren mientras está en la papelera, o que no se muestren después de restaurarlo.
refusal-by-tell-outline-state = Un cambio en un esquema no se comunicó a las demás funciones.
refusal-by-trash-remember-roles = Un cambio en los miembros de un proyecto no llegó a la función de la papelera. Puede que las personas equivocadas vean la papelera del proyecto.
refusal-by-trash-remember-standing = La función de la papelera no supo que un proyecto se creó, se movió a la papelera, se restauró o se eliminó. Puede que su papelera se muestre mientras el proyecto está en la papelera, o que no se muestre después de restaurarlo.
refusal-by-unlink-deleted-idea = Una idea eliminada no se pudo desvincular de sus escenas.
refusal-by-unpin-deleted-idea = Una idea eliminada no se pudo quitar de un tablero.
refusal-by-withdraw-invitation-if-project-gone = Una invitación no se retiró, aunque su proyecto se eliminó mientras tanto. Puede que su enlace aún sirva para aceptarla.
refusal-by-withdraw-invitations-of-deleted-project = Las invitaciones abiertas a un proyecto eliminado no se retiraron. Puede que sus enlaces aún sirvan para aceptarlas.
missing = No hay nada tejido en esta dirección.
not-found-hint = Quizá se eliminó, o la dirección no es correcta.
not-found-to-projects = A tus proyectos

moment =
    { $day } { $month ->
        [1] ene
        [2] feb
        [3] mar
        [4] abr
        [5] may
        [6] jun
        [7] jul
        [8] ago
        [9] sept
        [10] oct
        [11] nov
       *[12] dic
    } { $year }, { $hour }:{ $minute }

day =
    { $day } { $month ->
        [1] ene
        [2] feb
        [3] mar
        [4] abr
        [5] may
        [6] jun
        [7] jul
        [8] ago
        [9] sept
        [10] oct
        [11] nov
       *[12] dic
    } { $year }

deletion-pending-heading = Tu cuenta se va a eliminar
deletion-pending-asked = Lo pediste el { $asked }. El { $until } se eliminarán para siempre tu cuenta y los proyectos de los que solo tú eres miembro.
deletion-pending-nothing-lost = Hasta entonces no se pierde nada. Si conservas tu cuenta, sigues con la sesión iniciada y encuentras cada proyecto tal como lo dejaste.
deletion-pending-keep = Conservar mi cuenta
deletion-pending-let-go = Cerrar sesión y dejar que se elimine
deletion-pending-by-the-operator = El operador de esta instancia de Weaveling ha programado la eliminación de tu cuenta para el { $until }. Pregúntale si quieres conservarla.
deletion-pending-sign-out = Cerrar sesión
your-account-heading = Tu cuenta
your-account-delete-heading = Eliminar esta cuenta
your-account-delete-hint = Tu cuenta y todo lo que le pertenece se eliminan para siempre tras 30 días.
your-account-delete = Eliminar esta cuenta…
your-account-delete-question = ¿Eliminar tu cuenta?
your-account-delete-kept = Se cierra tu sesión en todas partes al instante. Tu cuenta y tu trabajo se conservan durante 30 días, hasta el { $until }. Inicia sesión antes para conservarlo todo. Después, desaparece para siempre.
your-account-delete-alone = Los proyectos de los que solo tú eres miembro también se eliminan.
your-account-delete-comments = Eliminar mis comentarios
your-account-delete-comments-hint = Si no, se quedan con los autores, sin tu nombre. Los eliminados se muestran como «Comentario eliminado», y las respuestas de los demás se quedan.
your-account-delete-password = Tu contraseña, para estar seguros de que eres tú
your-account-keep = Conservar mi cuenta
your-account-delete-confirm = Eliminar mi cuenta
your-account-hand-over-heading = Entrega primero estos proyectos
your-account-hand-over-hint = Eres la única persona propietaria de proyectos de los que también son miembros otras personas. Haz propietaria a una de ellas o elimina el proyecto. Después podrás eliminar tu cuenta.
your-account-hand-over-members = Miembros
your-account-hand-over-close = Cerrar

sign-in-heading = Iniciar sesión
sign-in-email = Correo electrónico
sign-in-password = Contraseña
sign-in-confirm = Iniciar sesión
passkey-sign-in = Iniciar sesión con una llave de acceso
passkey-or-password = o con tu contraseña
passkey-not-touched = No se usó ninguna llave de acceso. Inténtalo otra vez o inicia sesión con tu contraseña.
passkey-failed = Tu navegador no pudo pedir una llave de acceso. Inicia sesión con tu contraseña.
sign-out = Cerrar sesión
refused-email-malformed = Eso no es un correo electrónico como nombre@ejemplo.com.
refused-email-too-long = Un correo electrónico puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-account-name-blank = Una cuenta necesita un nombre.
refused-account-name-control-character = Un nombre no puede contener caracteres de control.
refused-account-name-too-long = Un nombre puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-password-too-short = Una contraseña necesita al menos { $min } caracteres; esta tiene { $actual }.
refused-password-too-long = Una contraseña puede tener como máximo { $max } caracteres; esta tiene { $actual }.
refused-verification-code-wrong = Ese código es incorrecto o ya no es válido. Pide uno nuevo si hace falta.
refused-sign-in-refused = El correo electrónico o la contraseña no son correctos.
refused-address-not-verified = Este correo electrónico aún no está confirmado. Introduce el código que te enviamos.
refused-not-signed-in = Primero inicia sesión.
sign-up-heading = Crear cuenta
sign-up-name = Tu nombre
sign-up-password-hint = Al menos 12 caracteres.
sign-up-confirm = Crear cuenta
sign-up-instead = ¿Aún no tienes cuenta? Créala
sign-in-instead = ¿Ya tienes cuenta? Inicia sesión
set-up-heading = Configurar esta instancia de Weaveling
set-up-hint = Esta instancia de Weaveling todavía no tiene operador. Crea una cuenta con el código del registro del servidor. En cuanto confirmes tu dirección, serás su operador.
set-up-code = Código del registro del servidor
invitation-accept-heading = Has recibido una invitación
invitation-accept-hint = Elige tu nombre y una contraseña. Tu cuenta usará el correo electrónico al que llegó la invitación.
invitation-signed-in = Has iniciado sesión como { $email }. Acepta la invitación para unirte al proyecto.
invitation-accept = Aceptar
invitation-accepted = Invitación aceptada. El proyecto aparecerá en tu lista en un momento.
invitation-decline = Rechazar
invitation-declined = Rechazaste la invitación.
invitation-decline-instead = Rechazar la invitación
invitation-declined-heading = Invitación rechazada
invitation-declined-hint = La rechazaste. Quien te invitó lo verá, y el enlace ya no funciona.
notifications = Notificaciones
notifications-waiting = { $count ->
        [one] Notificaciones: { $count } nueva
       *[other] Notificaciones: { $count } nuevas
    }
notifications-none = Ahora mismo no hay nada nuevo.
notifications-more = Esperan { $count } más. Descarta algunas para verlas.
ago-just-now = ahora mismo
ago-minutes = hace { $minutes } min
ago-hours = hace { $hours } h
notice-invitation-by = { $by } te invita a { $project } como { $role ->
        [owner] propietario/a
        [author] autor/a
       *[reader] lector/a
    }.
notice-invitation = Te invitan a { $project } como { $role ->
        [owner] propietario/a
        [author] autor/a
       *[reader] lector/a
    }.
notice-invitation-until = Abierta hasta el { $day }
notice-mentioned-open = Ver el comentario
notice-shared-read = Leer la copia
notice-comments-given-by = { $by } dejó { $given } en una copia de lectura de { $project }.
notice-comments-given = Alguien dejó { $given } en una copia de lectura de { $project }.
notice-comments-given-comments = { $count ->
        [one] 1 comentario
       *[other] { $count } comentarios
    }
notice-comments-open = Ver los comentarios
notice-replied-by = { $by } respondió a un comentario en { $project }.
notice-replied = Alguien respondió a un comentario en { $project }.
notice-replied-open = Ver la conversación
notice-not-delivered-open-copy = Abrir la copia de lectura
notice-not-delivered-open-invitations = Abrir las invitaciones
notification-settings-heading = Ajustes de notificaciones
notification-settings-lead = Elige cómo te enteras de cada tipo de aviso.
notification-settings-kinds = De qué te avisamos
notification-settings-mail-to = El correo va a { $email }, la dirección con la que inicias sesión.
notification-settings-mentioned = Alguien te menciona
notification-settings-mentioned-hint = En un comentario o una respuesta
notification-settings-comments = Comentarios en algo que observas
notification-settings-comments-hint = Comentarios para los miembros y para los lectores. Observas automáticamente lo que creas.
notification-settings-replied = Respuestas en algo que observas
notification-settings-replied-hint = En tus comentarios, y donde respondiste
notification-settings-shared = Algo se comparte contigo
notification-settings-shared-hint = Una copia de lectura, por un enlace hecho para tu dirección
notification-settings-invited = Te invitan a un proyecto
notification-settings-invited-hint = Siempre espera tu respuesta en la campana
notification-settings-role = Tu rol cambia
notification-settings-role-hint = En un proyecto al que perteneces
notification-settings-saved = Guardado.
blocked-heading = Bloqueado
blocked-lead = Lo que no puede llegarte y cómo volver a permitirlo.
blocked-projects = Proyectos que no pueden invitarte
blocked-projects-none = Ninguno todavía. Puedes bloquear un proyecto al rechazar su invitación.
blocked-projects-hint = No puede invitarte ni compartir nada contigo
blocked-projects-allow = Permitir de nuevo
blocked-projects-allowed = El proyecto puede volver a invitarte.
blocked-mail = Correo de esta instancia
blocked-mail-stopped = Sin correo de { $instance }
blocked-mail-hint = Nadie aquí puede hacer que te escriban. Los correos que pides tú siguen llegando.
blocked-mail-allow = Volver a escribirme
blocked-mail-allowed = Vuelves a recibir correo de esta instancia de Weaveling.
blocked-address-title = Deja que un proyecto vuelva a invitarte
blocked-address-hint = ¿Pediste a un proyecto, desde un correo suyo, que no volviera a invitarte? Indica la dirección a la que escribió y le enviaremos un enlace a lo que bloquea.
blocked-address-email = Tu dirección
blocked-address-ask = Envíame un enlace
blocked-address-account = ¿Tienes una cuenta con esta dirección? Sus bloqueos están en Tu cuenta › Bloqueados.
blocked-address-sign-in = Iniciar sesión
blocked-address-mailed-title = Revisa tu correo
blocked-address-mailed = Enviamos un enlace a { $address }. Abre lo que esta dirección bloquea aquí y sirve durante un día.
blocked-address-mailed-nothing = ¿No llega nada en unos minutos? Mira en el correo no deseado y vuelve a pedirlo.
blocked-address-mail-again = Enviar de nuevo
blocked-address-another = Otra dirección
blocked-address-listed-title = Lo que bloquea tu dirección
blocked-address-listed-lead = Lo que no puede llegar a la dirección a la que se envió este enlace, y cómo permitirlo de nuevo.
blocked-address-projects-none = Ninguno. Un proyecto se bloquea desde el enlace de un correo suyo, al pedir que te olviden.
blocked-address-nowhere-title = Este enlace ya no funciona
blocked-address-nowhere = Un enlace a lo que bloquea tu dirección sirve durante un día, y solo entero. Pide uno nuevo o cópialo otra vez desde el correo.
blocked-address-ask-anew = Pedir un enlace nuevo
notification-way-bell = Campana
notification-way-mail = Correo
notification-way-both = Campana y correo
notification-way-nothing = Nada
notice-invitation-unnamed-project = un proyecto
notice-invitation-join = Unirme
notice-invitation-decline = Rechazar
notice-invitation-decline-asked = ¿Rechazar la invitación?
notice-block-project = No volver a invitarme a este proyecto
notice-back = Volver
notice-block-offer = No volver a invitarme…
notice-block-asked = ¿Evitar que este proyecto vuelva a invitarte? La notificación se cierra con ello.
notice-block-confirm = No volver a invitarme
notice-invitation-joined = Te uniste a { $project }. Aparecerá en tu lista en un momento.
notice-invitation-declined = Rechazaste la invitación a { $project }.
notice-not-delivered-shared-copy = una copia de lectura
notice-not-delivered-shared = La invitación para { $to } a { $copy } de { $project } no se pudo entregar. Pasa su enlace tú.
notice-not-delivered-invitations = las invitaciones
notice-not-delivered-invited-project = La invitación para { $to } a { $project } no se pudo entregar. Retírala en { $invitations } y vuelve a invitar más tarde.
notice-not-delivered-invited-instance = La invitación para { $to } a esta instancia de Weaveling no se pudo entregar. Retírala en { $invitations } y vuelve a invitar más tarde.
notice-shared-copy = una copia de lectura
notice-shared-by = { $by } comparte { $copy } de { $project } contigo.
notice-shared = Alguien comparte { $copy } de { $project } contigo.
notice-mentioned-comment = en un comentario
notice-mentioned-by = { $by } te mencionó { $comment } en { $project }.
notice-mentioned = Te mencionaron { $comment } en { $project }.
notice-unnamed-project = un proyecto
notice-role-changed-by = { $by } cambió tu rol en { $project } a { $role ->
        [owner] propietario/a
        [author] autor/a
       *[reader] lector/a
    }.
notice-role-changed = Tu rol en { $project } ahora es { $role ->
        [owner] propietario/a
        [author] autor/a
       *[reader] lector/a
    }.
code-heading = Confirma tu correo
code-sent = Enviamos un código a { $email }.
code-field = Código
code-confirm = Confirmar
code-again = Enviar un código nuevo
code-sent-again = Un código nuevo va en camino.
code-confirmed = Tu correo está confirmado. Ya puedes iniciar sesión.
code-enter = Introducir el código
unreachable-heading = No se puede conectar con el servidor
try-again = Intentar de nuevo
account-menu = Cuenta: { $name }
reset-instead = ¿Olvidaste tu contraseña?
reset-heading = Elegir una contraseña nueva
reset-ask = Enviar un código
reset-password = Contraseña nueva
reset-confirm = Guardar la contraseña nueva
reset-done = Tu contraseña nueva está guardada. Ya puedes iniciar sesión con ella.
back-to-sign-in = Volver a iniciar sesión
refused-too-many-tries =
    { $minutes ->
        [one] Demasiados intentos. Espera un minuto antes de volver a intentarlo.
       *[other] Demasiados intentos. Espera { $minutes } minutos antes de volver a intentarlo.
    }
refused-limit-reached = Aquí no caben más. Caben como máximo { $most }.
refused-too-often =
    { $minutes ->
        [one] Acabas de hacer esto muchas veces. Espera un minuto.
       *[other] Acabas de hacer esto muchas veces. Espera { $minutes } minutos.
    }
refused-operator-code-wrong = Este no es el código que el servidor escribió en el registro.
account-menu-operator = Administrar instancia
path-account = Tu cuenta
path-person = Persona
person-not-there-heading = Nadie que ver
person-not-there = Esta persona no existe, o no compartís ningún proyecto.
person-more-later = Aquí habrá más sobre las personas con las que escribes.
security-heading = Seguridad
security-hint = Cómo inicias sesión en esta instancia de Weaveling.
security-second-step = Segundo paso
security-second-step-hint = Después de tu contraseña, Weaveling puede pedir un segundo paso, para que la contraseña sola no baste para iniciar sesión.
security-second-step-on = Activo desde { $when }
security-second-step-off = Desactivado
security-ways = Formas de iniciar sesión
security-ways-none = Por ahora solo tu contraseña.
security-mark-alone = inicia sesión sola
security-mark-second-step = segundo paso
security-app = Aplicación de autenticación
security-app-on-since = Activada desde el { $when }
security-app-actions = Acciones para la aplicación de autenticación
security-codes = Códigos de recuperación
security-codes-left = Quedan { $left } de 10
security-set-up-app = Configurar una aplicación de autenticación
security-password = Tu contraseña, para asegurarnos de que eres tú
security-key-named = Llave de seguridad «{ $name }»
security-key-added = Añadida el { $when }
security-key-actions = Acciones para { $name }
security-add-key = Añadir una llave de seguridad
key-name = Nombre
key-name-example = YubiKey azul
key-made-heading = Tu llave está creada
key-made-hint = Tu navegador la ha registrado. Dale un nombre que reconozcas. La usarás como segundo paso después de tu contraseña.
key-made-dismiss = No añadirla
key-made-done = Añadir la llave
key-added = La llave está añadida. Se cerró tu sesión en todos los demás sitios.
key-added-with-codes = La llave está añadida, y al iniciar sesión ahora se pide un segundo paso. Se cerró tu sesión en todos los demás sitios.
key-not-made = No se creó ninguna llave.
key-held-here = Esta llave ya está añadida a tu cuenta.
key-failed = Tu navegador no pudo crear una llave. Prueba con otro navegador o llave.
key-rename = Cambiar nombre
key-rename-heading = Cambiar el nombre de «{ $name }»
key-rename-confirm = Guardar
key-remove = Quitar
key-remove-heading = ¿Quitar «{ $name }»?
key-remove-hint = Ya no podrás iniciar sesión con esta llave, y se cierra tu sesión en todos los demás sitios.
key-remove-confirm = Quitar
key-removed = La llave está quitada. Se cerró tu sesión en todos los demás sitios.
security-passkey-named = Llave de acceso «{ $name }»
security-add-passkey = Añadir una llave de acceso
security-new-passkey = Llave de acceso
security-new-key = Llave de seguridad
security-welcome = Tu cuenta está lista. Puedes añadir ahora una llave de acceso o un segundo paso, o más adelante en esta página.
security-welcome-later = Ahora no, llévame a mis proyectos
key-promote = Usar como llave de acceso
key-promote-heading = Convertir «{ $name }» en llave de acceso
key-promote-hint = La llave se configura de nuevo como llave de acceso, para que pueda iniciar tu sesión por sí sola. Tu navegador te pide tocarla y su PIN o tu huella. Después sustituye a la llave tal como está ahora. Si era tu único segundo paso, al iniciar sesión ya no se pide ninguno, tus códigos de recuperación dejan de funcionar y se cierra tu sesión en todos los demás sitios.
key-promote-confirm = Convertir en llave de acceso
key-promoted = La llave es ahora una llave de acceso e inicia tu sesión por sí sola.
key-demote = Usar como segundo paso
key-demote-heading = Usar «{ $name }» como segundo paso
key-demote-hint = La llave de acceso ya no inicia tu sesión por sí sola. Al iniciar sesión se pide primero tu contraseña y después la llave. Se cierra tu sesión en todos los demás sitios.
key-demote-confirm = Usar como segundo paso
key-demoted = La llave de acceso es ahora tu segundo paso.
key-demoted-with-codes = La llave de acceso es ahora tu segundo paso, y al iniciar sesión se pide después de tu contraseña. Se cerró tu sesión en todos los demás sitios.
two-step-unavailable = Esta instancia de Weaveling aún no admite el inicio de sesión en dos pasos. Pide a quien la opera que lo configure.
two-step-set-up-anew = Configurar de nuevo
two-step-set-up-heading = Configurar el inicio de sesión en dos pasos
two-step-set-up-hint = Después de tu contraseña, Weaveling te pedirá un código de una aplicación de tu teléfono.
two-step-scan = 1 · Escanea esto con tu aplicación de autenticación
two-step-qr = Código QR para tu aplicación de autenticación
two-step-cannot-scan = ¿No puedes escanearlo? Escribe esta clave:
two-step-copy-key = Copiar clave
two-step-code = 2 · Escribe el código que muestra tu aplicación
two-step-cancel = Cancelar
two-step-confirm = Confirmar
two-step-nothing-yet = Nada cambia hasta que se confirme este código.
two-step-on-now = El inicio de sesión en dos pasos está activado. Se cerró tu sesión en todos los demás lugares.
two-step-codes-heading = Guarda estos códigos de recuperación
two-step-codes-hint = Si pierdes tu teléfono, puedes usar cada código una vez en lugar del código de la aplicación. Solo se muestran ahora.
two-step-codes-download = Descargar como texto
two-step-codes-copy = Copiar
two-step-codes-print = Imprimir
two-step-codes-kept = Los he guardado en un lugar seguro
two-step-done = Listo
copy-done = Copiado
copy-refused = No se pudo copiar
second-step-code = El código que muestra tu aplicación para Weaveling
second-step-confirm = Confirmar
second-step-key-touch = Toca tu llave de seguridad.
second-step-key-use = Usar la llave
second-step-key-not-touched = No se tocó ninguna llave. Inténtalo otra vez o usa otra forma.
second-step-key-failed = Tu navegador no pudo pedir la llave. Usa otra forma.
second-step-another-way = Usar otra forma
second-step-first-from-now-on = Usar esta forma primero a partir de ahora
another-way-heading = Otra forma
another-way-hint = Elige cómo confirmar esta vez que eres tú.
another-way-key = Llave de seguridad
another-way-key-hint = Toca tu llave
another-way-app = Aplicación de autenticación
another-way-app-hint = Escribe el código que muestra
another-way-recovery = Código de recuperación
another-way-recovery-hint = Cada código funciona una vez
another-way-asked-first = Se pide primero ahora mismo
security-preferred-way = Pedir primero
security-preferred-key = Una llave de seguridad
security-preferred-key-hint = Tocar la llave
security-preferred-app = La aplicación de autenticación
security-preferred-app-hint = Escribir el código que muestra
security-preferred-last-used = La que usé la última vez
security-preferred-last-used-hint = La forma que usaste la última vez, en cualquier dispositivo
second-step-recovery-code = Uno de tus códigos de recuperación
second-step-recovery-hint = Cada código sirve una vez. En mayúsculas o minúsculas, con o sin guion.
second-step-no-codes = ¿No te quedan códigos ni tienes el teléfono? Quien opera esta instancia de Weaveling puede desactivar el inicio de sesión en dos pasos.
second-step-not-you = ¿no eres tú?
second-step-ran-out = El inicio de sesión tardó demasiado. Inicia sesión de nuevo.
recovery-note = Iniciaste sesión con un código de recuperación; quedan { $left }. ¿Perdiste tu teléfono?
recovery-note-last = Ese era tu último código de recuperación. Crea códigos nuevos, o vuelve a configurar el inicio de sesión en dos pasos, antes de cerrar sesión.
recovery-note-set-up-anew = Configurar de nuevo el inicio de sesión en dos pasos
two-step-draw-codes = Crear códigos nuevos
two-step-draw-codes-hint = Los códigos nuevos sustituyen a los anteriores, que dejan de funcionar.
two-step-codes-drawn = Se crearon códigos de recuperación nuevos. Los anteriores ya no funcionan.
two-step-turn-off = Desactivar
two-step-turn-off-hint = Al iniciar sesión ya no se pide un código de tu aplicación, y se cierra tu sesión en todos los demás sitios. Si no hay ninguna llave configurada como segundo paso, tus códigos de recuperación también dejan de funcionar.
two-step-set-up-password-hint = Primero escribe tu contraseña. Después verás el código que debes añadir a tu app. Configurarla de nuevo sustituye la app que usas ahora y tus códigos de recuperación.
security-add-passkey-hint = Primero escribe tu contraseña. Después tu navegador pide la llave de acceso.
security-add-key-hint = Primero escribe tu contraseña. Después tu navegador pide la llave.
security-password-go-on = Continuar
two-step-turned-off = El inicio de sesión en dos pasos está desactivado. Se cerró tu sesión en todos los demás lugares.
instance-account-two-step = Inicio de sesión en dos pasos
instance-account-ways-in = Formas de iniciar sesión
instance-account-actions = Acciones para { $name }
instance-ways-dialog = Cómo inicia sesión { $name }
instance-ways-password = Contraseña
instance-ways-password-hint = Elegida al registrarse, cambiada al restablecer la contraseña
instance-ways-always-kept = no se puede quitar
instance-ways-signs-in-alone = inicia sesión por sí sola
instance-ways-second-step = segundo paso
instance-ways-remove = Quitar
instance-ways-remove-named = Quitar { $name }
instance-ways-turn-off = Desactivar
instance-ways-turn-off-app = Desactivar la app
instance-ways-removing = Quitar «{ $name }»
instance-ways-turning-off = Desactivar la app de autenticación
instance-ways-still-password = { $name } sigue iniciando sesión con la contraseña. Se cierran todas sus sesiones.
instance-ways-still-second-step = { $name } sigue iniciando sesión con la contraseña y un segundo paso. Se cierran todas sus sesiones.
instance-ways-password-alone = { $name } iniciará sesión solo con la contraseña hasta que vuelva a configurar un segundo paso. Sus códigos de recuperación dejan de valer y se cierran todas sus sesiones.
instance-ways-make-sure = Asegúrate antes, fuera de Weaveling, de que realmente lo pide esa persona. El historial de la cuenta muestra que lo hiciste tú.
instance-ways-keep = Conservar
instance-ways-remove-passkey = Quitar la llave de acceso
instance-ways-remove-key = Quitar la llave
instance-ways-close = Cerrar
operator-heading = Administrar instancia
operator-you-are = Eres quien opera esta instancia de Weaveling.
operator-become-heading = Convertirte en operador
operator-become-hint = Introduce el código que el servidor escribió en su registro al arrancar.
operator-code = Código
operator-become-confirm = Convertirme en operador
operator-no-accounts = Esta instancia de Weaveling no tiene cuentas, así que no tiene operador.
refused-account-locked = Esta cuenta está bloqueada.
refused-not-an-operator = Solo quien opera esta instancia de Weaveling puede hacer esto.
refused-operator-cannot-be-locked = No se puede bloquear a quien opera la instancia.
refused-lock-reason-blank = Bloquear una cuenta requiere un motivo.
refused-lock-reason-control-character = Un motivo no puede contener caracteres de control.
refused-lock-reason-too-long = Un motivo puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-account-id-invalid = Ese no es un identificador de cuenta válido.
refused-account-not-found = Esa cuenta no existe.
instance-sections = Secciones
instance-accounts-heading = Cuentas
instance-accounts-more = Mostrar más
instance-account-signed-up = Registrada el { $when }
instance-account-unverified = Dirección sin confirmar
instance-invitations-heading = Invitaciones
instance-invite-confirm = Invitar
instance-invite-emails = Direcciones de correo
instance-invite-emails-hint = Sepáralas con comas o espacios, o pega una lista. Cada una recibe su propia invitación.
instance-invitation-withdraw = Retirar
instance-invitation-invite-again = Invitar de nuevo
instance-invitations-none = Ahora mismo no hay nadie invitado.
instance-invitations-more = Mostrar más invitaciones
instance-invitation-issued = Invitado el { $when }
instance-invitation-open = Abierta hasta el { $when }
instance-invitation-expired = Caducó el { $when }
instance-invitation-declined-address-has-account = No hace falta: este correo electrónico ya tiene una cuenta
instance-invitation-declined-turned-down = Rechazada
instance-account-operator = Opera la instancia
instance-account-locked = Bloqueada desde el { $when }
instance-account-lock = Bloquear…
instance-account-unlock = Desbloquear
instance-account-leaving = Se elimina el { $when }
instance-account-delete = Eliminar la cuenta…
instance-account-keep = Conservar esta cuenta
instance-delete-dialog = ¿Eliminar la cuenta de { $name }?
instance-delete-hint = Se cierra la sesión de { $name } en todas partes y no puede iniciarla. Su cuenta se conserva durante 30 días, hasta el { $until }, y hasta entonces puedes conservarla. Después se elimina junto con los proyectos de los que solo esa persona es miembro. Asegúrate antes, fuera de Weaveling, de que se quiere. El historial de la cuenta muestra que lo hiciste tú.
instance-delete-hand-over = { $name } es la última persona propietaria de proyectos de los que otras personas son miembros. Primero tiene que entregarlos.
instance-delete-confirm = Eliminar la cuenta
instance-lock-dialog = Bloquear a { $name }
instance-lock-hint = { $name } sale de su sesión al instante y no puede volver a entrar hasta que se desbloquee la cuenta. El motivo se guarda con el bloqueo y se muestra aquí.
instance-lock-reason = Motivo
instance-lock-confirm = Bloquear
refused-last-operator = El último operador no puede renunciar al rol, o nadie podría administrar esta instancia de Weaveling.
refused-operator-address-not-verified = Solo una cuenta con la dirección confirmada puede operar la instancia.
refused-locked-cannot-become-operator = Una cuenta bloqueada no puede operar la instancia.
refused-signing-up-by-invitation-only = En esta instancia de Weaveling solo se puede crear una cuenta por invitación.
refused-invitation-invalid = El enlace de esta invitación no es válido o ya no funciona.
refused-invitation-expired = Esta invitación ha caducado. Pide una nueva.
refused-invitation-paused = El proyecto de esta invitación está en la papelera. La invitación se podrá aceptar en cuanto se restaure el proyecto.
refused-email-address-has-account = Este correo electrónico ya tiene una cuenta. Inicia sesión.
refused-invitation-for-another-address = Esta invitación se envió a otra dirección. Inicia sesión con esa dirección para aceptarla.
refused-invitation-not-by-an-operator = En esta instancia de Weaveling solo se puede crear una cuenta con una invitación de quien la opera. Pídele que te invite.
refused-totp-unavailable = Esta instancia de Weaveling aún no admite el inicio de sesión en dos pasos. Pide a quien la opera que lo configure.
refused-totp-nothing-being-set-up = Hay que empezar de nuevo a configurar el inicio de sesión en dos pasos.
refused-totp-code-wrong = Ese no es el código que muestra tu aplicación. Espera al siguiente e inténtalo otra vez.
refused-recovery-code-wrong = Ese no es uno de tus códigos de recuperación, o ya se usó.
refused-no-second-factor = Esta cuenta no tiene inicio de sesión en dos pasos.
refused-keys-unavailable = Esta instancia de Weaveling aún no puede añadir llaves. Pide a quien la opera que fije su dirección pública.
refused-no-key-being-added = Hay que empezar de nuevo a añadir la llave.
refused-no-key-being-asked = Hay que volver a empezar a pedir la llave.
refused-key-refused = La respuesta de tu navegador no creó ninguna llave para esta instancia de Weaveling. Inténtalo otra vez.
refused-key-held-already = Esta llave ya pertenece a una cuenta.
refused-no-such-key = Esta cuenta no tiene esa llave.
refused-key-id-invalid = Ese no es un identificador de llave válido.
refused-key-name-taken = Otra de tus llaves ya tiene este nombre.
refused-key-name-blank = Una llave necesita un nombre.
refused-key-name-control-character = El nombre de una llave no puede contener caracteres de control.
refused-key-name-too-long = El nombre de una llave puede tener como máximo { $max } caracteres; este tiene { $actual }.
refused-too-many-keys = Una cuenta tiene como máximo 20 llaves. Quita una primero.
refused-password-wrong = Esa no es tu contraseña.
refused-projects-to-hand-over = Eres la última persona propietaria de proyectos de los que otras personas son miembros. Primero haz propietaria de cada uno a otra persona.
refused-no-deletion-pending = No hay ninguna eliminación pendiente para esta cuenta.
refused-deletion-asked-by-the-operator = El operador de esta instancia de Weaveling pidió eliminar esta cuenta, así que solo el operador puede cancelarlo.
refused-preferred-way-unknown = Elige la aplicación, una llave o la forma que usaste la última vez.
refused-key-role-unknown = Una llave es o bien una llave de acceso o bien un segundo paso.
instance-account-appoint = Hacer operador
instance-account-dismiss = Quitar el rol de operador
instance-appoint-dialog = Hacer de { $name } un operador
instance-appoint-hint = { $name } podrá administrar esta instancia de Weaveling como tú: listar las cuentas, bloquearlas y desbloquearlas, y nombrar operadores o quitarles el rol.
instance-appoint-confirm = Hacer operador
instance-dismiss-dialog = Quitar el rol de operador a { $name }
instance-dismiss-hint = { $name } ya no podrá administrar esta instancia de Weaveling.
instance-dismiss-yourself-hint = Ya no podrás administrar esta instancia de Weaveling, y solo otro operador podrá devolverte el rol.
instance-dismiss-confirm = Quitar el rol
refused-public-url-missing = Esta instancia de Weaveling no sabe dónde se sirve, así que sus invitaciones no llevarían a ninguna parte. Pide a quien la opera que fije su dirección pública.
refused-invitation-id-invalid = Ese no es un identificador de invitación válido.
refused-invitation-not-found = Esa invitación no existe.
refused-invitation-already-accepted = Esta invitación ya fue aceptada.
refused-too-late-to-try-again = Este cambio es demasiado antiguo para volver a intentarlo.
refused-listener-invalid = Ese no es un nombre de receptor válido.
refused-rebuild-unknown-list = Esa lista no existe.
refused-rebuild-already-running = Esta lista ya se está reconstruyendo.

members-link = Miembros
members-link-of = Miembros: { $names }
share = Compartir
share-title = Compartir «{ $project }»
share-people = Quién tiene acceso
share-invited = Invitaciones
share-all-members = Todos los miembros e invitaciones
members-heading = Miembros
members-hint = Quién puede leer y escribir en este proyecto.
members-you = (tú)
members-unnamed = Nombre aún desconocido
presence-here = Escribe aquí
presence-writing = { $name } está escribiendo aquí
formatting = Formato
formatting-bold = Negrita
formatting-italic = Cursiva
formatting-quote = Comillas
formatting-clear = Quitar el formato
formatting-link = Enlace
formatting-comment = Comentar (Ctrl+Alt+M)
formatting-link-address = Dirección del enlace
formatting-link-set = Poner el enlace
formatting-link-remove = Quitar el enlace
formatting-link-refused = Solo las direcciones web y de correo pueden ser enlaces.
figure-toolbar = Imagen
figure-small = Pequeña
figure-medium = Mediana
figure-full = Ancho completo
figure-remove = Quitar la imagen
figure-missing = Imagen no disponible
figure-caption = Pie de foto
image-uploading = Subiendo { $name }…
image-choice-title = Insertar una imagen
image-choice-whose = De quién son las imágenes
image-choice-project = Este proyecto
image-choice-mine = Mis imágenes
image-choice-upload = Subir una nueva…
image-choice-none = Aún no hay imágenes.
image-choice-more = Mostrar más
image-choice-cancel = Cancelar
image-choice-delete = Eliminar esta imagen
image-choice-delete-asking = ¿Eliminar esta imagen para siempre?
image-choice-delete-confirm = Eliminar
image-choice-delete-keep = Conservar
image-choice-in-use = Esta imagen aún se usa en:
image-choice-in-use-hint = Quítala primero de allí y luego elimínala.
image-choice-in-copy-hint = Una copia de lectura conserva sus imágenes hasta que se elimina.
image-choice-here = Imagen subida el { $when }
image-choice-own = Tu propia imagen, subida el { $when }
image-choice-elsewhere = Imagen en { $project }, subida el { $when }
image-choice-elsewhere-unnamed = Imagen en otro proyecto, subida el { $when }
image-copying = Añadiendo la imagen…
adding-insert = Insertar
adding-image = Imagen…
members-role-owner = Propietario/a
members-role-author = Autor/a
members-role-reader = Lector/a
roles-changed = Tu rol ha cambiado a { $role }.
members-invite-someone = Invitar a alguien
members-role-owner-may = Invita, cambia los roles y borra el proyecto.
members-role-author-may = Lee y escribe.
members-role-reader-may = Solo lee.
members-role-of = Rol de { $name }
members-remove = Quitar
members-leave = Salir
members-sections = Secciones
members-people = Personas
members-invited = Invitaciones
members-invite-as = Como
members-invite-people = Direcciones de correo o personas con las que trabajas
members-invite-people-hint = Separa las direcciones con comas o espacios. Las personas con las que trabajas reciben una notificación; sus direcciones nunca se muestran.
members-worked-with = Personas con las que trabajas
members-worked-with-in = Contigo en { $projects }
members-only-owner = Propietario/a, la única persona
members-last-owner-heading = Eres la única persona propietaria
members-last-owner-hint = Antes de salir, haz propietaria a otra persona. Si no, nadie podría invitar, cambiar los roles ni mover este proyecto a la papelera.
members-new-owner = Nueva persona propietaria
members-candidate = { $name } ({ $role })
members-stay = Quedarme
members-hand-over = Ceder y salir
members-alone-heading = No hay nadie más
members-alone-hint = Este proyecto no tiene otros miembros, así que si salieras, no quedaría nadie en él. Muévelo a la papelera en su lugar, donde se puede restaurar durante 30 días, o invita a alguien y cédeselo primero.
members-trash-project = Mover el proyecto a la papelera

decimal-point = { "," }
size-bytes = { $amount }{ "\u00A0" }B
size-kilobytes = { $amount }{ "\u00A0" }KB
size-megabytes = { $amount }{ "\u00A0" }MB
size-gigabytes = { $amount }{ "\u00A0" }GB
size-terabytes = { $amount }{ "\u00A0" }TB

refused-asset-id-invalid = Ese no es un identificador de imagen válido.
refused-asset-not-an-image = Este archivo no es una imagen que Weaveling pueda usar. Sube una imagen JPEG, PNG, GIF o WebP.
refused-asset-image-unreadable = No se pudo leer esta imagen. Puede que esté dañada.
refused-asset-image-too-large = Esta imagen es demasiado grande. Puede tener como máximo 50 megapíxeles, y ningún lado de más de 16.384 píxeles.
refused-asset-limit-reached =
    { $bound ->
        [upload] Una imagen puede ocupar como máximo { $most }.
        [instance] Esta instancia de Weaveling no tiene espacio para esta imagen. Ocupa { $used } de { $most }. Pide más espacio a quien la gestiona.
        [account] No te queda espacio para esta imagen. Usas { $used } de { $most }. Elimina lo que ya no necesites en Almacenamiento, en tu cuenta.
        [project] Este proyecto no tiene espacio para esta imagen. Usa { $used } de { $most }. Elimina las imágenes que ya no usa, o pide más espacio a quien gestiona esta instancia de Weaveling.
       *[other] No queda espacio para esta imagen.
    }
refused-asset-no-account = Solo una cuenta con sesión iniciada puede tener imágenes propias.
refused-asset-limit-uncountable = Ese límite es demasiado grande.
refused-asset-sort-unknown = La lista no se puede ordenar así.
refused-asset-type-unknown = Los archivos de ese tipo no se pueden listar.
refused-image-from-elsewhere = Se ha omitido una imagen de otro lugar. Solo se llevan las imágenes que copiaste de tus propios proyectos.
refused-asset-cursor-invalid = La lista no puede continuar desde ahí. Vuelve a cargarla.

storage-heading = Almacenamiento
storage-used = { $used } de { $most } ocupados
storage-used-unbounded = { $used } ocupados
storage-lead = Todos los archivos multimedia que subiste, a proyectos y como propios.
storage-hint = Borra lo que ya no necesites para liberar espacio.
storage-sort = Ordenar por
storage-sort-newest = Las más recientes primero
storage-sort-largest = Las más grandes primero
storage-media = Tus archivos multimedia
storage-none = Todavía no has subido nada.
storage-own = Tu archivo propio
storage-in-project = En { $project }
storage-in-a-project = En un proyecto
storage-detail = { $size } · subida el { $when }
storage-more = Mostrar más
storage-view = Ver más grande
storage-view-close = Cerrar
storage-used-in = Usado en
storage-use-picture = Tu foto de cuenta
storage-use-other = Algo que esta versión no conoce
storage-use-finding = Buscando la escena…
storage-use-scene-closed = Una escena que no puedes abrir
storage-use-reading-copy = Copia de lectura «{ $name }»
storage-use-reading-copy-until = Copia de lectura «{ $name }», se elimina el { $day }
storage-use-finding-copy = Buscando la copia de lectura…
storage-use-reading-copy-closed = Una copia de lectura que no puedes abrir
storage-delete = Borrar
storage-mark-picture = imagen de tu cuenta
storage-mark-in-use = en uso
storage-mark-read-only = solo lectura
storage-delete-heading = ¿Borrar este archivo?
storage-delete-hint = El archivo se borra para siempre. No se puede deshacer.
storage-delete-confirm = Borrar el archivo

size-unit-megabytes = MB
size-unit-gigabytes = GB
instance-storage-hint = Cuánto espacio ocupan los archivos multimedia en esta instancia de Weaveling.
instance-storage-accounts = Cuentas
instance-storage-find = Buscar una cuenta
instance-storage-find-hint = Nombre o correo electrónico
instance-storage-none = Ninguna cuenta ocupa espacio todavía.
instance-storage-no-match = Ninguna cuenta coincide.
instance-storage-own-limit = Límite propio
instance-storage-change-limit = Cambiar el límite
instance-storage-limit-heading = Límite de almacenamiento de { $name }
instance-storage-limit-hint = Sin un límite propio, la cuenta tiene el límite habitual para cuentas.
instance-storage-limit-amount = Límite
instance-storage-limit-unit = Unidad
instance-storage-limit-invalid = Escribe un número mayor que 0.
instance-storage-limit-cancel = Cancelar
instance-storage-limit-default = Usar el límite habitual
instance-storage-limit-save = Guardar

instance-storage-projects = Proyectos
instance-storage-find-project = Buscar un proyecto
instance-storage-find-project-hint = Nombre del proyecto
instance-storage-no-projects = Ningún proyecto ocupa espacio todavía.
instance-storage-no-project-match = Ningún proyecto coincide.
instance-storage-owners = Propietarios: { $names }
refused-picture-id-invalid = Ese no es un identificador de imagen válido.
refused-language-unknown = Weaveling no habla ese idioma.
refused-asset-in-use = Este archivo todavía está en uso, así que no se puede borrar.
your-account-picture-hint = Se muestra en la cabecera y dondequiera que aparezca la lista de miembros.
your-account-picture-choose = Elegir una imagen…
your-account-picture-change = Cambiar la imagen…
your-account-picture-remove = Quitar la imagen
your-account-picture-unreadable = No se pudo leer este archivo como imagen.
picture-replaced-heading = ¿Qué hacemos con tu imagen anterior?
picture-replaced-hint = Puedes guardarla como archivo en tu almacenamiento o borrarla para siempre.
picture-keep = Guardarla como archivo
picture-delete = Borrarla
picture-frame-heading = Elige lo que muestra tu imagen
picture-frame-hint = Arrastra la imagen para moverla y amplíala con el control deslizante. El círculo muestra lo que ven los demás.
picture-frame-move = La imagen. Arrástrala o usa las flechas para moverla.
picture-frame-zoom = Zoom
picture-frame-confirm = Usar esta imagen
picture-removed-heading = ¿Quitar tu imagen?
picture-removed-hint = Puedes guardar la imagen como archivo en tu almacenamiento o borrarla para siempre.
picture-remove-keep = Quitar y guardar el archivo
picture-remove-delete = Quitar y borrar el archivo
your-account-security-on = El inicio de sesión en dos pasos está activado
your-account-security-off = Todavía no hay un segundo paso configurado
your-account-codes-left = Quedan { $left } de 10 códigos de recuperación
your-account-security-manage = Gestionar la seguridad
your-account-storage-link = Tus archivos multimedia
your-account-notifications-hint = Elige cómo te enteras de las menciones, de lo que se comparte contigo y de los cambios de rol.
your-account-notifications-link = Elegir cómo te avisamos
links-open = Compartir…
copy-bar = Esta copia
watching = Observar
watching-told = Recibir avisos de nuevos comentarios en esta copia
copy-watched = Observas esta copia.
links-title = Enlaces a «{ $copy }»
links-intro = Quien sigue un enlace lee esta copia y la comenta, y nada más del proyecto. Sus comentarios se quedan cuando se retira un enlace.
links-new = Nuevo enlace
links-none = Todavía no hay enlaces. Crea uno para compartir esta copia con gente de fuera del proyecto.
links-joined = { $joined } se unieron
links-joined-of = { $joined } de { $at_most } se unieron
links-password = pide una contraseña
links-made = creado { $day }
links-withdrawn-on = retirado { $day }
links-copy = Copiar enlace
links-withdraw = Retirar
links-withdraw-asked = Ya nadie se une con él, y quien se unió no puede volver. Sus comentarios se quedan.
links-withdraw-confirm = Retirar para siempre
links-keep = Mantenerlo
links-show-all = { $withdrawn ->
        [0] Mostrar los { $count } enlaces
       *[other] Mostrar los { $count } enlaces, { $withdrawn } de ellos retirados
    }
links-close = Cerrar
links-new-title = Un enlace nuevo
links-purpose = Para qué es
links-purpose-hint = Solo tú y los demás autores lo veis, para distinguir los enlaces.
links-how-many = Cuántos pueden unirse
links-anyone = Cualquiera con él
links-at-most = Como máximo
links-at-most-count = Como máximo tantos
links-counted = Se cuenta a quien se une, no a quien vuelve.
links-ask-password = Pedir una contraseña
links-password-field = La contraseña
links-password-once = Pásala ahora: no se vuelve a mostrar.
links-until = El enlace funciona hasta que la copia se cierre o hasta que lo retires.
links-make = Crear el enlace
links-tab = Enlaces · { $count }
joined-tab = Quién se unió · { $count }
known-tab = Invitados conocidos · { $count }
links-tab-short = Enlaces
joined-tab-short = Unidos
known-tab-short = Conocidos
known-none = Todavía no se puede volver a invitar a nadie. Los invitados aparecen aquí cuando lo permiten al unirse.
known-copy = leyó { $copy }
known-contacted = último contacto { $day }
known-with-account = tiene una cuenta
known-invite = Invitar a { $copy }
known-invited = Invitado
known-in-copy = En { $copy }
known-remove = Quitar
known-remove-asked = ¿Quitar a { $name }?
known-remove-only-hint = Sigue leyendo donde se unió, pero ya no puedes volver a invitarle y ya no recibe correos cuando le mencionan.
known-remove-entirely-hint = Como si hubiera pedido ser olvidado: su acceso termina, sus borradores se eliminan y su nombre y su dirección se olvidan. Lo que envió se queda.
known-keep = Mantener
known-remove-only = Solo de esta lista
known-remove-entirely = Por completo
links-invite = Invitar por correo
invite-title = Invitar por correo
invite-addresses = Direcciones de correo o invitados conocidos
invite-addresses-hint = Sepáralas con comas o saltos de línea, o pega una lista. Cada una recibe un enlace propio, por el que solo esa persona puede unirse.
invite-remove = Quitar { $address }
invite-not-an-address = «{ $address }» no es una dirección de correo.
invite-too-many = Como mucho { $max } a la vez.
invite-language = Idioma de la invitación
invite-language-hint = El correo se escribe en este idioma. Al principio es el idioma en que usas Weaveling.
invite-suggested = Invitados conocidos
invite-known-told = Los invitados conocidos reciben el aviso en el idioma con el que se unieron.
invite-password-tell = Diles tú la contraseña, por correo, por mensaje o en persona. La invitación solo dice que el enlace pide una; nunca incluye la contraseña.
invite-until = Los enlaces funcionan hasta que la copia se cierre o hasta que los retires.
invite-send = { $count ->
        [one] Enviar la invitación
       *[other] Enviar { $count } invitaciones
    }
links-for-one = para una persona
links-known = invitado conocido
links-told-by-notice = avisado por una notificación
links-mail-again = Enviar de nuevo
links-mail-again-asked = ¿Enviar de nuevo la invitación a { $address }? Lleva el mismo enlace que antes.
links-mail-again-confirm = Enviarla de nuevo
links-more = Más sobre { $link }
invited = { $count ->
        [one] La invitación está en camino.
       *[other] { $count } invitaciones están en camino.
    }
joined-none = Todavía no se ha unido nadie.
joined-through = mediante «{ $purpose }»
joined-on = se unió el { $day }
joined-with-account = tiene una cuenta
joined-by-email = localizable por correo
joined-no-email = sin correo
joined-shut-out-on = excluido el { $day }
joined-former-account = Una cuenta antigua
joined-shut-out = Excluir
joined-let-back-in = Volver a dejar entrar
joined-shut-out-asked = ¿Excluir a { $name }? Ya no podrá leer esta copia ni comentarla. Los comentarios que ya dio se quedan. Los borradores no enviados se descartan tras 7 días, salvo que la vuelvas a dejar entrar.
joined-keep = Mantener
joined-shut-out-confirm = Excluir
joined-send-again = Enviar su enlace de nuevo
joined-send-again-asked = ¿Enviar a { $name } un enlace nuevo? Va por correo a la dirección que dejó. El enlace que tiene ahora deja de funcionar, y se cierra su sesión en todos los dispositivos hasta que abra el nuevo. Los comentarios que ya dio se quedan.
joined-send-again-confirm = Enviarlo de nuevo
joined-sent-again = enlace nuevo enviado
joined-not-sent-again = no enviado
guest-shared-by = { $by } comparte contigo
guest-shared = Compartido contigo
guest-open-until = abierto a tus comentarios hasta { $day }
guest-open = abierto a tus comentarios
guest-password = Contraseña
guest-password-hint = El acceso requiere una contraseña.
guest-name = Tu nombre
guest-name-hint = Los autores lo ven junto a tus comentarios.
guest-email = Tu correo, si quieres
guest-email-hint = Te enviamos tu propio enlace para volver desde cualquier dispositivo. También permite que los autores te mencionen. Nadie ve la dirección.
guest-email-invited-hint = Tomada de tu invitación. Te enviamos tu propio enlace para volver desde cualquier dispositivo. Cámbiala, o bórrala si prefieres no darla.
guest-mentions-by-mail = Avísame por correo cuando alguien me mencione
guest-mentions-by-mail-hint = Quien trabaja en ella puede mencionarte en un comentario. Cada correo explica cómo dejar de recibirlos.
guest-start = Empezar a leer
guest-as-yourself = Leer como { $name }
guest-as-yourself-hint = Tus comentarios llevan tu nombre. Te unes solo a esta copia, no al proyecto.
guest-as-guest-instead = Unirme como invitado
guest-for-account = Esta invitación se hizo para tu cuenta. Inicia sesión y la encontrarás en tus notificaciones.
guest-for-account-sign-in = Iniciar sesión
guest-how-to-read = ¿Cómo quieres leer?
guest-way-guest = Como invitado
guest-way-guest-hint = Solo un nombre. Sin cuenta.
guest-way-new-account = Con una cuenta nueva
guest-way-new-account-hint = Todo lo compartido contigo está en un solo lugar.
guest-way-sign-up = Registrarse…
guest-sign-up-to-read = Regístrate para leer «{ $subject }». Luego lo lees con tu nombre.
guest-way-account = Con tu cuenta
guest-way-account-hint = Inicia sesión aquí. Luego lees con tu nombre.
guest-way-sign-in = Iniciar sesión…
guest-sign-in-to-read = Inicia sesión para leer «{ $subject }». Luego lo lees con tu nombre.
guest-another-way = Leer de otra forma
guest-own-link-title = Tu propio enlace
guest-own-link = Te trae de vuelta como tú, en cualquier dispositivo. Guárdalo para ti: quien lo tenga lee y escribe como tú.
guest-own-link-label = Tu propio enlace
guest-copy-own-link = Copiar
guest-own-link-mailed = También lo enviamos a tu correo.
shared-with-you = Compartido contigo
shared-listings = Tus listas
shared-with-you-tagline = Obras que otros te pidieron leer. Les das tu opinión; siguen siendo suyas.
shared-with-you-empty = Todavía no se ha compartido nada contigo.
shared-reading-copy = Copia de lectura
shared-reading-copy-by = Copia de lectura · compartida por { $by }
shared-closed-on = cerrada a comentarios el { $day }
shared-drafts-waiting = { $drafts ->
        [one] 1 borrador sin enviar
       *[other] { $drafts } borradores sin enviar
    }
shared-joined = te uniste el { $day }
guest-nowhere-title = Este enlace no lleva a ninguna parte
guest-nowhere = Puede que se haya retirado o borrado. Pregunta a quien te lo envió.
guest-sign-in-nowhere = Un enlace de un correo te da acceso una vez, durante siete días. Tu propio enlace te sigue trayendo de vuelta.
guest-full-title = Este enlace ya no deja entrar a nadie más
guest-full = Ya se unieron todos para quienes era. Pide uno propio a quien te lo envió.
guest-closed-title = Está cerrado
guest-closed = Ya no se puede leer ni comentar.
guest-welcome-back = Hola de nuevo, { $name }
guest-reading-now = Estás leyendo
guest-drafts-waiting = { $drafts ->
        [one] Tu borrador te espera.
       *[other] Tus { $drafts } borradores te esperan.
    }
guest-go-on-reading = Seguir leyendo
guest-open-comment = Abrir el comentario
guest-no-session-title = Aquí no estás leyendo como invitado
guest-no-session = Abre tu propio enlace para seguir leyendo.
guest-menu = Menú de { $name }
guest-rename = Cambiar tu nombre
guest-rename-save = Guardar
guest-send-link = Enviarme mi enlace de nuevo
guest-link-sent = Un enlace nuevo va de camino a tu correo. El anterior ya no funciona, y se ha cerrado la sesión en tus otros dispositivos.
guest-link-not-sent = No se pudo enviar tu enlace. Inténtalo de nuevo en un momento.
guest-mentions-mail = Correo si me mencionan
guest-mentions-on = Te avisaremos por correo cuando alguien te mencione.
guest-mentions-off = Ya no te avisaremos por correo cuando alguien te mencione.
guest-invite-again = Los autores pueden volver a invitarme
guest-invite-again-hint = Pueden invitarte más adelante a leer más de esta obra. Puedes retirarlo cuando quieras.
guest-invite-again-item = Pueden volver a invitarme
guest-invite-again-on = Los autores pueden volver a invitarte.
guest-invite-again-off = Los autores ya no te invitarán.
guest-forget = Olvidarme
guest-forget-title = ¿Salir y ser olvidado?
guest-forget-hint = Dejas esta obra como invitado. Tus sesiones terminan en todos los dispositivos y tus borradores se eliminan. Tu nombre y tu dirección se olvidan. Tus comentarios se quedan con los autores, sin tu nombre, salvo que los elimines abajo. No se puede deshacer.
guest-forget-confirm = Olvidarme
guest-forget-block = No volver a invitarme a esta obra
guest-forget-block-hint = Para ello solo se guarda una huella de tu dirección, nunca la dirección misma.
guest-forget-comments = Eliminar mis comentarios
guest-forget-comments-hint = Se mostrarán como «Comentario eliminado». Las respuestas de los demás se quedan.
guest-forgotten-title = Te hemos olvidado
guest-forgotten = Tu nombre, tu dirección y tus borradores ya no están.
guest-forget-nowhere = El enlace para olvidarte no está completo. Cópialo otra vez entero desde el correo.
guest-consent-not-saved = No se pudo guardar. Inténtalo de nuevo en un momento.
guest-leave = Salir en este dispositivo
guest-not-left = No se pudo salir ahora. Inténtalo de nuevo en un momento.
guest-not-you = ¿No eres tú?
guest-shut-out-title = Ya no puedes leer esto
guest-shut-out = Los autores lo cerraron para ti. Lo que les enviaste se queda con ellos.
guest-own-link-again = ¿Te uniste en otro dispositivo? Pide que te envíen tu propio enlace de nuevo
guest-own-link-again-email = El correo con el que te uniste
guest-own-link-again-hint = Se envía un enlace nuevo. El anterior deja de funcionar, y donde siga abierto, se cierra tu sesión.
guest-own-link-send = Enviar
guest-own-link-on-its-way = Si te uniste con esa dirección, un enlace nuevo va en camino.
unsubscribed-title = Ya no recibes correos de { $instance }
unsubscribed-hint = Ya nadie puede hacer que esta instancia de Weaveling te envíe correos: ni invitaciones, ni menciones, ni avisos. Los correos que pides tú, como un código para iniciar sesión, siguen llegando.
unsubscribed-undo = Volver a recibir correos
unsubscribed-again-title = Vuelves a recibir correos de { $instance }
unsubscribed-again-hint = Las invitaciones, menciones y avisos te llegan como antes.
unsubscribed-redo = Dejar de recibirlos de todos modos
unsubscribed-nowhere-title = Este enlace no lleva a ninguna parte
unsubscribed-nowhere = El enlace al final de un correo detiene los correos. Cópialo otra vez entero desde el correo.
