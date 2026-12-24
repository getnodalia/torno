# Pendiente para la próxima versión · Pending for the next release

## Español

### Novedades

- **Piezas STEP muy grandes.** Una pieza de 130 MB que antes se rechazaba ahora se abre en 42 segundos, y guardarla justo después pasa de 95 segundos a 1,6.
- **Tubos largos con agujeros** con muchos menos triángulos: el núcleo de un reactor de 81 MB pasa de unos 24 millones a 6,6 millones.
- **Iconos propios.** La cinta y los paneles usan dibujos hechos por Nodalia: piezas sólidas y redondeadas, siempre con la misma separación entre ellas, y cada pieza tiene el color de lo que representa.
- **Un mismo lenguaje.** Todas las apps de ingeniería dibujan sus iconos con el mismo juego, así que una misma orden se ve igual en todas.
- **Nítidos en claro y en oscuro.** Los bordes se ajustan a los píxeles de la pantalla, y una orden desactivada se ve en un solo tono.
- **Los sólidos no cambian.** Las operaciones en 3D siguen con sus iconos en volumen.
- **Icono de la aplicación nuevo.** Henry Maudslay sigue siendo la cara de Torno, ahora dibujado por Nodalia, delante de un gran engranaje. Las apps de ingeniería comparten el fondo de grafito y una forma luminosa en su color, para reconocerlas juntas de un vistazo.
- **Tu proveedor de IA de Nodalia, también en Torno.** Si ya usas el asistente en Letra, Celdas, Forja u otra app de Nodalia, Torno muestra ese proveedor como un agente más, con su modelo, sin volver a pedirte la clave. Aparece en el chat y en Preferencias → IA → Agentes, donde puedes probarlo, elegir otro modelo solo para Torno, darle sus propios permisos o hacerlo el predeterminado. Si acabas de configurarlo en otra app, pulsa Actualizar.
- **Aviso claro si falta el modelo.** Un proveedor compartido sin modelo elegido lo dice antes de enviar el primer mensaje, en lugar de mostrar el error del servidor.
- **Banner de carga**: aparece al instante al abrir Torno, con el nombre, la versión, el progreso y la fotografía de Lewis Hine de un mecánico de central eléctrica (1920), de dominio público, en claro y en oscuro. Se cierra en cuanto la aplicación está lista, o después del tiempo mínimo que elijas en Preferencias › General (1, 2, 3 o 5 segundos).
- **Se puede desactivar** en Preferencias › General. Sin él, la ventana se abre directamente.
- **Fabricación** en su propio espacio de trabajo: ajuste de la pieza, planeado, contorno, cajera, ranura, chaflán y taladrado con entrada en rampa, ciclos G81/G83/G84/G85, contornos sacados de un croquis, biblioteca de herramientas, trayectoria dibujada sobre el diseño, simulación del material y G-code ISO o GRBL.
- **Fresado 3D** (experimental): desbaste por niveles, pasadas paralelas que siguen la superficie y acabado de paredes por niveles sobre un cuerpo entero, con herramientas planas, tóricas o de bola.
- **Lo que queda frente a la pieza**: la ventana de Fabricación dice cuánto material falta por quitar y cuánto se ha cortado de la propia pieza, y marca los dos puntos en el diseño. Las cajeras pueden tener lados abiertos.
- **Reproducir la trayectoria**: la herramienta recorre el camino dibujada con su forma, a las velocidades del programa, con una línea de tiempo.
- **STEP**: la punta de un agujero taladrado que caía a unos nanómetros del vértice de su cono ya no se pierde al volver a abrir el archivo.
- **Ventana más ordenada**: selector de espacios de trabajo como desplegable, historial flotante sobre el modelo, y cinta, menús y barra de navegación con el diseño de Nodalia.
- **Controles propios**: ventanas, diálogos, formularios, menús, paneles, tablas, Inicio, Preferencias y temas están reescritos con el diseño de Nodalia. Los controles de la vista 3D van en una columna a la derecha.

### Notas

- Tus agentes de siempre no cambian: el de Nodalia va el último de la lista y solo se usa si no hay otro o si lo eliges.
- Torno solo lee la configuración y la clave compartidas; para cambiarlas o quitarlas, hazlo en la app donde las pusiste.
- **Probado** con las pruebas de la interfaz y con la ventana real en Linux; no se probó en macOS ni en Windows reales, ni con un proveedor de IA real.

## English

### What's new

- **Very large STEP parts.** A 130 MB part that was refused now opens in 42 seconds, and saving it right afterwards goes from 95 seconds to 1.6.
- **Long pipes with holes** take far fewer triangles: an 81 MB reactor core goes from about 24 million to 6.6 million.
- **Our own icons.** The ribbon and the panels use drawings made by Nodalia: solid, rounded pieces with the same gap between them, and each piece has the colour of what it stands for.
- **One language.** All the Engineering apps draw their icons from the same set, so the same command looks the same in every one.
- **Sharp in light and dark.** Edges are fitted to the pixels of the screen, and a disabled command is drawn in a single tone.
- **Solids stay as they are.** The 3D operations keep their icons in volume.
- **A new app icon.** Henry Maudslay is still the face of Torno, now drawn by Nodalia, in front of a large gear. The Engineering apps share the graphite ground and one luminous shape in their colour, so they are recognised together at a glance.
- **Your Nodalia AI provider, in Torno too.** If you already use the assistant in Letra, Celdas, Forja or another Nodalia app, Torno shows that provider as one more agent, with its model, without asking for the key again. It is in the chat and in Preferences → AI → Agents, where you can test it, pick another model for Torno alone, give it its own permissions or make it the default. If you have just set it up in another app, press Refresh.
- **A clear notice when the model is missing.** A shared provider with no model chosen says so before the first message is sent, instead of showing the server's error.
- **Loading banner**: it appears at once when Torno opens, with the name, the version, the progress and Lewis Hine's photograph of a power house mechanic (1920), in the public domain, in light and dark. It closes as soon as the app is ready, or after the minimum time chosen in Preferences › General (1, 2, 3 or 5 seconds).
- **It can be turned off** in Preferences › General. Without it the window opens directly.
- **Manufacture** in its own workspace: setup, facing, contour, pocket, slot, chamfer and drilling with ramped entry, G81/G83/G84/G85 cycles, outlines from a sketch, a tool library, the toolpath drawn over the design, material simulation and ISO or GRBL G-code.
- **3D milling** (experimental): roughing by levels, parallel passes that follow the surface and finishing of walls by levels over a whole body, with flat, bull-nose or ball tools.
- **What is left against the part**: the Manufacture window says how much material is still to take off and how much was cut from the part itself, and marks both points on the design. Pockets can have open sides.
- **Path playback**: the tool runs along the path, drawn to its shape, at the speeds of the program, with a time line.
- **STEP**: the tip of a drilled hole that fell a few nanometres off the apex of its cone is no longer lost when the file is opened again.
- **A tidier window**: the workspace switcher is a drop-down, the history floats over the model, and the ribbon, menus and navigation bar follow the Nodalia design.
- **Our own controls**: windows, dialogs, forms, menus, panels, tables, Home, Preferences and themes are rewritten to the Nodalia design. The 3D view controls sit in a column at the right.

### Notes

- The agents you already use do not change: the Nodalia one is last in the list and is used only when there is no other or when you choose it.
- Torno only reads the shared settings and key; to change or remove them, do it in the app where you set them.
- **Tried** with the interface tests and with the real window on Linux; not tried on real macOS or Windows machines, nor with a real AI provider.
