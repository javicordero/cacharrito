<h1 align="center">Cacharrito</h1>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/terminal-dark.png">
    <img src="docs/assets/terminal.png" alt="Cacharrito" width="72">
  </picture>
</p>

<p align="center"><strong>Un emulador de terminal nativo en Rust, con toda su interfaz dibujada por Rune.</strong></p>

<p align="center">Terminal para Arch Linux + KDE Plasma · Pre-alfa · Proyecto #002 de <em>My PC, My Software</em></p>

<p align="center">
  <a href="scripts/install.sh"><img alt="Linux · Arch" src="https://img.shields.io/badge/Linux-Arch-23764A?style=flat-square&amp;labelColor=202025&amp;logo=linux&amp;logoColor=8FE0A5"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-23764A?style=flat-square&amp;labelColor=202025&amp;logo=rust&amp;logoColor=8FE0A5"></a>
  <a href="docs/PLAN.md"><img alt="Pre-alfa" src="https://img.shields.io/badge/Pre--alpha-23764A?style=flat-square&amp;labelColor=202025"></a>
  <a href="docs/ARCHITECTURE.md"><img alt="Licencia: TBD" src="https://img.shields.io/badge/License-TBD-23764A?style=flat-square&amp;labelColor=202025"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-23764A?style=flat-square&amp;labelColor=202025&amp;logo=x&amp;logoColor=8FE0A5"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<p align="center">
  <a href="#my-pc-my-software">El proyecto</a> · <a href="#instalar-con-ia">Instalar con IA</a> · <a href="#instalación-manual">Instalación manual</a>
  · <a href="#primera-ejecución">Primera ejecución</a> · <a href="#funciones-destacadas">Funciones destacadas</a> · <a href="#atajos">Atajos</a>
</p>

Cacharrito es un emulador de terminal escrito en Rust: un núcleo de terminal sobre un PTY
real, una capa de configuración TOML y una interfaz Rune. Es un único proceso nativo, sin
Electron y sin runtime web. La plataforma objetivo es Arch Linux + KDE Plasma 6 + Wayland;
Windows 11 + WSL2 Arch es el entorno de desarrollo. Está en pre-alfa (versión del workspace
`0.0.1`).

**Pruébalo:** compila el workspace, ejecuta `cargo run -p cacharrito`, escribe `pwd` y pulsa
Intro. La shell imprime el directorio de trabajo en el panel de terminal.

## My PC, My Software

Instalé Arch Linux y KDE Plasma en un viejo HP Pavilion y paré justo antes de descargar los
programas de siempre. Cacharrito es una de las herramientas que me estoy haciendo con Rust y
[Rune](https://github.com/anomalyco/rune).

![My PC, My Software: el portátil del proyecto y las siete fichas de proyecto, con Cacharrito (#002) resaltado en verde](docs/assets/desktop-es.png)

### ¿Cómo contaría en el diario por qué tarda tanto una compilación?

| Proyecto | Una entrada del diario, paso a paso |
| :--- | :--- |
| `#002` **[Cacharrito](#primera-ejecución)** | **Lanzo la compilación en la terminal.** |
| `#004` Chivato | Miro qué procesos consumen CPU. |
| `#001` Capturador | Capturo las dos ventanas y las combino en una imagen. |
| `#003` Cajonera | Muevo el PNG a la carpeta del diario. |
| `#005` Papelillo | Escribo la explicación en Markdown. |
| `#000` My PC, My Software | Publico la entrada en español e inglés. |

## Instalar con IA

Todavía no hay ninguna release ni paquete de Arch publicado, así que no hay nada que
descargar. El repositorio es privado: ejecuta este bloque en una máquina que ya tenga la
copia del proyecto. La instalación en Linux aún no está validada en la máquina objetivo.

```text
Compila e instala Cacharrito para mi usuario de Linux desde esta copia
(el repositorio es privado; no lo clones desde GitHub).
Instala las dependencias de Arch de docs/BUILD.md: base-devel,
git, rustup, pkgconf, libxkbcommon, wayland, mesa,
vulkan-icd-loader, fontconfig, freetype2. Pregunta antes de usar sudo.
Desde la raíz del repositorio, detente si falla algún paso:
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
Comprueba el ejecutable y el lanzador:
test -x ~/.local/bin/cacharrito
test -f ~/.local/share/applications/io.github.javicordero.Cacharrito.desktop
Dime cómo abrirlo o qué falta.
```

## Instalación manual

### Arch Linux / WSL2 Arch

Instala las dependencias de [docs/BUILD.md](docs/BUILD.md) y compila en el sistema de
archivos de Linux (por ejemplo `~/src/cacharrito`), **nunca en `/mnt/c`**. Desde la raíz del
repositorio:

```sh
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
~/.local/bin/cacharrito
```

`scripts/install.sh` escribe el ejecutable, la entrada de escritorio, los iconos, el
terminfo y los fragmentos de shell bajo `~/.local`; nunca toca tu configuración de Cacharrito.
Para probar la aplicación sin instalarla, ejecuta `cargo run -p cacharrito`.

<details>
<summary>Desinstalar</summary>

`PREFIX="$HOME/.local" bash scripts/uninstall.sh` elimina exactamente los archivos que
instala `install.sh`. Tu configuración en `~/.config/cacharrito` y los archivos de configuración
de tu shell no se tocan.

</details>

<details>
<summary>Compilar en Windows 11</summary>

Instala Git, Rust para `x86_64-pc-windows-msvc`, Visual Studio Build Tools con la carga de
trabajo de C++ y el SDK de Windows. Después, desde la raíz del repositorio:

```powershell
cargo run -p cacharrito
```

Las compilaciones debug de Rune pueden necesitar una pila de 64 MiB en el hilo principal;
ver [docs/BUILD.md](docs/BUILD.md) y [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

</details>

### Paquete de Arch

`packaging/arch/PKGBUILD` es una plantilla sin publicar y sin validar. No la instales tal
cual; ver [packaging/arch/README.md](packaging/arch/README.md).

## Primera ejecución

Ejecuta `cargo run -p cacharrito` (o el `cacharrito` instalado) y escribe `pwd` en la terminal. Tu
shell se ejecuta en un PTY real e imprime el directorio actual. Cacharrito se reabre en el último
directorio de trabajo en el que se cerró; `--working-directory DIR` lo sustituye en un solo
arranque. Arrastra sobre la salida para seleccionarla, pulsa `Ctrl+Mayús+C` para copiarla y
`Ctrl+Mayús+V` para pegarla. La rueda o `Mayús+RePág` / `Mayús+AvPág` recorren el historial; al
escribir vuelves al prompt.

## Funciones destacadas

- **Una sola ventana nativa.** Rune dibuja la superficie de terminal y es dueño de la
  ventana, la GPU y la capa de plataforma; el núcleo de terminal no depende de Rune.
- **PTY real, shell real.** Cacharrito ejecuta tu shell; el autocompletado, las sugerencias y el
  historial siguen siendo suyos.
- **Lo básico de una terminal.** Selección arrastrando, copiar y pegar, historial, zoom de
  fuente y pantalla completa.
- **Pestañas y último directorio.** Abre, cambia y cierra pestañas con su propia shell y estado;
  las nuevas heredan el directorio activo y el siguiente arranque reabre el último.
- **Configuración TOML.** Temas, atajos y rutas XDG, con interfaz en inglés y en español.
- **Temas incluidos.** Cacharrito (oscuro, el predeterminado), Ember Dark y Ember Light.
  `theme = "auto"` elige hoy el tema oscuro; la detección del color del sistema está
  pendiente.
- **Integración con la shell.** Fragmentos OSC 7/133/0 opcionales para bash, zsh, fish y pwsh, con
  títulos limpios de carpeta y de comando en marcha en las pestañas.

La paleta de comandos y los menús contextuales aún no están en la interfaz. El panel de ajustes en la propia ventana (botón de engranaje en la barra de pestañas o `Ctrl+Coma`) edita apariencia, terminal, notificaciones, actualizaciones y el propio archivo de configuración, guardando con el mismo escritor validado que preserva comentarios. En instalaciones gestionadas, una actualización preparada aparece como una pill \u00abActualizar \u00b7 {versi\u00f3n}\u00bb sobre la barra de pesta\u00f1as: al pulsarla se instala y se reinicia cuando todos los paneles est\u00e1n idle en el prompt; en caso contrario queda pendiente hasta quedar idle o al salir. La entrada terminfo `cacharrito` se incluye, pero la interfaz todavía
exporta `TERM=xterm-256color`. La barra de pestañas se oculta con una sola pestaña
(`tab-bar = "auto"`); también admite `always` y `never`. Ver [docs/PLAN.md](docs/PLAN.md).

## Atajos

Valores por defecto, reasignables en `config.toml`:

| Acción | Atajo por defecto |
| --- | --- |
| Seleccionar texto | Arrastrar |
| Copiar la selección | `Ctrl+Mayús+C` |
| Pegar | `Ctrl+Mayús+V` |
| Abrir el enlace bajo el cursor | `Ctrl+clic` |
| Dividir a la derecha | `Ctrl+Mayús+Intro` |
| Cerrar panel | `Ctrl+Mayús+Retroceso` |
| Panel siguiente / anterior | `F6` / `Mayús+F6` |
| Recorrer el historial | Rueda, `Mayús+RePág` / `Mayús+AvPág` |
| Pantalla completa | `F11` |
| Fuente mayor / menor / predeterminada | `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` |
| Recargar la configuración | `Ctrl+Mayús+Coma` |
| Ajustes | `Ctrl+Coma` o el botón de engranaje |
| Nueva pestaña | `Ctrl+Mayús+T` |
| Cerrar pestaña | `Ctrl+Mayús+W` |
| Buscar en el historial | `Ctrl+Mayús+F` |
| Pestaña siguiente / anterior | `Ctrl+Tab` / `Ctrl+Mayús+Tab`, `Ctrl+AvPág` / `Ctrl+RePág` |
| Salir | `Ctrl+Mayús+Q` |

Las pestañas también se pueden pulsar, cerrar con su botón × o con el botón central, crear
con el botón `+` y renombrar a mano con doble clic (solo en tiempo de ejecución; al
reiniciar la aplicación los nombres manuales se olvidan). Las teclas sin asignar van a la shell, y en KDE/Wayland el compositor puede
capturar antes una combinación. Ver [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md).

## Documentación

| Documento | Contenido |
|---|---|
| [docs/README.md](docs/README.md) | Índice de toda la documentación |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Arquitectura v1, decisiones, presupuestos y riesgos |
| [docs/PLAN.md](docs/PLAN.md) | Hitos, propiedad de rutas y criterios de aceptación |
| [docs/BUILD.md](docs/BUILD.md) | Compilación en Windows y Arch/WSL |
| [docs/USAGE.md](docs/USAGE.md) | CLI, uso y estado actual |
| [docs/CONFIG.md](docs/CONFIG.md) | Esquema, referencia y validación de configuración |
| [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md) | Mapa de atajos por defecto y reglas |
| [docs/BENCHMARKS.md](docs/BENCHMARKS.md) | Protocolo reproducible de benchmarks y línea base de los hosts de desarrollo |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | Problemas conocidos y esperados |
| [docs/ARCHITECTURE-LINKS.md](docs/ARCHITECTURE-LINKS.md) | Índice de documentos de arquitectura e investigación |

## Licencia

**TBD.** La licencia del proyecto aún no está decidida (cuestión abierta Q2; la arquitectura
recomienda MIT). Todavía no existe un archivo de licencia en el repositorio, así que no se
debe asumir permiso de reutilización del contenido. Los proyectos de terceros estudiados o
usados conservan sus propias licencias.

## Créditos

- [Rune](https://github.com/anomalyco/rune) de Anomaly (MIT): el framework de interfaz con el
  que se construye Cacharrito. Cacharrito no sustituye a Rune.
- Terminales estudiadas como referencia: Alacritty, kitty, Ghostty, WezTerm, Rio, foot y
  Konsole, además de su documentación y sus suites de test.
- Librerías Rust usadas: `alacritty_terminal` (Apache-2.0), `portable-pty`,
  `unicode-width`, `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `thiserror`,
  `bitflags` y `log`.

No se ha copiado código fuente de estos proyectos: sus mecanismos y comportamiento se
estudiaron en el código y la documentación, y la implementación de Cacharrito es código propio
contra interfaces documentadas. Las notas por proyecto están en `docs/research/`.

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/">LinkedIn</a></p>
