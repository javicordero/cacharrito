<h1 align="center">Cacharrito</h1>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/terminal-dark.png">
    <img src="docs/assets/terminal.png" alt="Cacharrito" width="72">
  </picture>
</p>

<p align="center"><strong>Sugerencias al escribir. Dos terminales en una pestaña.</strong></p>

<p align="center">Terminal nativa para Linux y Windows · Pre-alfa · Proyecto #002 de <em>My PC, My Software</em></p>

<p align="center">
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v0.1.0"><img alt="Linux · 0.1.0" src="https://img.shields.io/badge/Linux-0.1.0-23764A?style=flat-square&amp;labelColor=202025&amp;logo=linux&amp;logoColor=8FE0A5"></a>
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v0.1.0"><img alt="Windows x64 · 0.1.0" src="https://img.shields.io/badge/Windows_x64-0.1.0-23764A?style=flat-square&amp;labelColor=202025&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iIzhGRTBBNSIgZD0iTTAgMy40NDkgNy43NSAyLjF2OS40NTFIME0xMC45NDkgOS42MDIgMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoNy43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTMuMDUxLTEuNjAxIi8%2BPC9zdmc%2B"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-23764A?style=flat-square&amp;labelColor=202025&amp;logo=rust&amp;logoColor=8FE0A5"></a>
  <a href="docs/PLAN.md"><img alt="Pre-alfa" src="https://img.shields.io/badge/Pre--alfa-23764A?style=flat-square&amp;labelColor=202025"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-23764A?style=flat-square&amp;labelColor=202025&amp;logo=x&amp;logoColor=8FE0A5"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<p align="center">
  <a href="#descargar-cacharrito-010">Descargar</a> · <a href="#my-pc-my-software">El proyecto</a> · <a href="#instalar-con-ia">Instalar con IA</a> · <a href="#instalación-manual">Instalación manual</a>
  · <a href="#atajos">Atajos</a> · <a href="#privacidad-y-documentación">Documentación</a>
</p>

![Cacharrito en el tema oscuro, con las pestañas build, cacharrito y logs abiertas](docs/assets/app-tabs-dark-0.1.0.png)

**Sugerencias al escribir**
Tu shell puede sugerirte cómo completar un comando. Cacharrito ejecuta tu shell real en un PTY, reenvía las teclas que espera su editor de línea y pinta el resultado; no dibuja sugerencias propias. Consulta la [integración con la shell](assets/shell-integration/README.md) para las notas opcionales de ble.sh y pwsh.

**Una pestaña, dos terminales**
Cada terminal funciona de forma independiente y puedes ajustar el espacio que ocupa. `Ctrl+Mayús+Intro` divide el panel enfocado a la derecha, arrastrar el divisor redimensiona los paneles y `F6` / `Mayús+F6` mueve el foco entre ellos.

**Busca en la terminal**
Puedes buscar texto en la salida de la terminal y saltar de una coincidencia a otra. `Ctrl+Mayús+F` busca en el historial (texto literal); Intro va a la coincidencia siguiente, Mayús+Intro a la anterior y Esc cierra la búsqueda.

**Archivos y enlaces**
Las rutas y los enlaces se abren desde la terminal. `Ctrl+clic` abre hipervínculos OSC 8, URL `http://`/`https://`, URL `file://` y rutas locales (absolutas, `~/...` o relativas al directorio del panel); otros esquemas nunca se abren.

**Retoma donde lo dejaste**
Al reabrir la terminal, vuelves a la última carpeta que usaste. Cacharrito recuerda el último directorio de trabajo; `--working-directory DIR` lo sustituye en un solo arranque.

**Pestañas, temas y ajustes**
Abre, cambia, cierra y renombra pestañas, cada una con su propia shell, y elige entre los temas incluidos (Cacharrito oscuro por defecto, Ember Dark y Ember Light). El botón de engranaje en la barra de pestañas o `Ctrl+Coma` abre una ventana de ajustes independiente, que edita la configuración TOML con el mismo escritor validado; `Ctrl+Mayús+Coma` la recarga.

Arrastra sobre la salida para seleccionarla, `Ctrl+Mayús+C` la copia y `Ctrl+Mayús+V` la pega. La rueda o `Mayús+RePág` / `Mayús+AvPág` recorren el historial, `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` cambian el tamaño de la fuente y `F11` activa la pantalla completa.

## Descargar Cacharrito 0.1.0

Primera release pública, todavía pre-alfa (0.1.0, no 1.0). Los artefactos Linux están compilados en Ubuntu 24.04 (glibc 2.39 o posterior); la plataforma objetivo sigue siendo Arch Linux + KDE Plasma 6 + Wayland, cuya validación en la máquina real está aún pendiente. En Windows 11 el instalador no está firmado, así que SmartScreen puede avisar.

| Plataforma | Descarga directa |
| --- | --- |
| Windows x64 | [Instalador (.exe)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Paquete (.deb)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/cacharrito_0.1.0-1_amd64.deb) |
| Linux x86_64 | [Instalación por usuario (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/SHA256SUMS) · [Notas de la versión](https://github.com/javicordero/cacharrito/releases/tag/v0.1.0)

El tarball y el instalador de Windows son instalaciones gestionadas: pueden buscar actualizaciones firmadas en la app. El .deb se actualiza con el gestor de paquetes y el AppImage descargando el archivo nuevo; tu configuración se conserva en ambos casos.

## My PC, My Software

Instalé Arch Linux y KDE Plasma en un viejo HP Pavilion y paré justo antes de descargar los programas de siempre. Cacharrito es una de las herramientas que me estoy haciendo con Rust y [Rune](https://github.com/anomalyco/rune), el framework que dibuja toda su interfaz: un núcleo de terminal sobre un PTY real y una capa de configuración TOML, en un único proceso nativo, sin Electron y sin runtime web.

Está en pre-alfa (versión del workspace `0.1.0`). La plataforma objetivo es Arch Linux + KDE Plasma 6 + Wayland; también compila y se ejecuta en Windows 11 desde el código fuente, con WSL2 Arch como el otro entorno de desarrollo.

[Descubre My PC, My Software →](https://mypcmysoftware.com/)

## Instalar con IA

Para compilar desde el código fuente en Linux, copia este bloque en un agente con acceso
a la terminal. El repositorio es público (v0.1.0); la instalación en Linux aún no está
validada en la máquina objetivo.

```text
Compila e instala Cacharrito para mi usuario de Linux desde el repositorio público
https://github.com/javicordero/cacharrito (v0.1.0).
Instala las dependencias de Arch de docs/BUILD.md: base-devel,
git, rustup, pkgconf, libxkbcommon, wayland, mesa,
vulkan-icd-loader, fontconfig, freetype2. Pregunta antes de usar sudo.
Clona el repositorio si hace falta y, desde su raíz, detente si falla
algún paso:
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
Comprueba el ejecutable y el lanzador:
test -x ~/.local/bin/cacharrito
test -f ~/.local/share/applications/io.github.javicordero.Cacharrito.desktop
Dime cómo abrirlo o qué falta.
```

## Instalación manual

### Windows x64

[Descarga v0.1.0 (.exe)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x64-setup.exe) y verifica la [suma SHA-256 y las notas de instalación](https://github.com/javicordero/cacharrito/releases/tag/v0.1.0) antes de ejecutar el instalador sin firmar. Se instala para tu usuario, sin permisos de administrador, en `%LOCALAPPDATA%\Programs\cacharrito`; abre Cacharrito desde Inicio. Windows 11 es el objetivo de prueba. Las instalaciones gestionadas pueden buscar actualizaciones firmadas en la app (Ajustes).

<details>
<summary>Compilar la última versión para Windows desde el código</summary>

Instala Git, Rust para `x86_64-pc-windows-msvc`, Visual Studio Build Tools con la carga de trabajo de C++ y el SDK de Windows. Después, desde la raíz del repositorio:

```powershell
git clone https://github.com/javicordero/cacharrito.git
cd cacharrito
cargo build --release -p cacharrito
.\target\release\cacharrito.exe
```

Las compilaciones debug con `cargo run -p cacharrito` pueden necesitar una pila de 64 MiB en el hilo principal; ver [docs/BUILD.md](docs/BUILD.md) y [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

</details>

### Arch Linux / WSL2 Arch

Descarga los [artefactos Linux de v0.1.0](https://github.com/javicordero/cacharrito/releases/tag/v0.1.0) (compilados en Ubuntu 24.04, glibc 2.39 o posterior):

```bash
# Tarball por usuario, sin root:
tar -xzf Cacharrito-0.1.0-x86_64.tar.gz
PREFIX="$HOME/.local" bash Cacharrito-0.1.0-x86_64/install.sh
~/.local/bin/cacharrito

# O paquete Debian/Ubuntu:
sudo apt install ./cacharrito_0.1.0-1_amd64.deb
cacharrito

# O el AppImage (sin instalar; no usa el actualizador integrado):
chmod +x Cacharrito-0.1.0-x86_64.AppImage
./Cacharrito-0.1.0-x86_64.AppImage
```

Para compilar desde el código en su lugar, instala las dependencias de [docs/BUILD.md](docs/BUILD.md) y compila en el sistema de
archivos de Linux (por ejemplo `~/src/cacharrito`), **nunca en `/mnt/c`**. Desde la raíz del
repositorio:

```sh
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
~/.local/bin/cacharrito
```

`scripts/install.sh` escribe el ejecutable, la entrada de escritorio, los iconos, el
terminfo y los fragmentos de shell bajo `~/.local`; nunca toca tu configuración de Cacharrito.
Para probar la aplicación sin instalarla, ejecuta `cargo run -p cacharrito`, escribe `pwd`
y pulsa Intro.

<details>
<summary>Desinstalar</summary>

`PREFIX="$HOME/.local" bash scripts/uninstall.sh` elimina exactamente los archivos que
instala `install.sh`. Tu configuración en `~/.config/cacharrito` y los archivos de configuración
de tu shell no se tocan.

</details>

### Paquete de Arch

`packaging/arch/PKGBUILD` es una plantilla sin publicar y sin validar. No la instales tal
cual; ver [packaging/arch/README.md](packaging/arch/README.md).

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
| Buscar en el historial | `Ctrl+Mayús+F` |
| Recorrer el historial | Rueda, `Mayús+RePág` / `Mayús+AvPág` |
| Pantalla completa | `F11` |
| Fuente mayor / menor / predeterminada | `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` |
| Recargar la configuración | `Ctrl+Mayús+Coma` |
| Ajustes | `Ctrl+Coma` o el botón de engranaje |
| Nueva pestaña | `Ctrl+Mayús+T` |
| Cerrar pestaña | `Ctrl+Mayús+W` |
| Pestaña siguiente / anterior | `Ctrl+Tab` / `Ctrl+Mayús+Tab`, `Ctrl+AvPág` / `Ctrl+RePág` |
| Salir | `Ctrl+Mayús+Q` |

Las pestañas también se pueden pulsar, cerrar con su botón × o con el botón central, crear
con el botón `+` y renombrar a mano con doble clic (solo en tiempo de ejecución; al
reiniciar la aplicación los nombres manuales se olvidan). Las teclas sin asignar van a la shell, y en KDE/Wayland el compositor puede
capturar antes una combinación. Ver [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md).

## Privacidad y documentación

Tu configuración vive en `~/.config/cacharrito/config.toml` y el último directorio de trabajo en `$XDG_STATE_HOME/cacharrito/state.toml`; no se crea nada en el primer arranque. Los [fragmentos opcionales de integración](assets/shell-integration/README.md) para bash, zsh, fish y pwsh informan del directorio actual (OSC 7) y de un título limpio de carpeta o de comando en marcha; en Linux también se usa el directorio del proceso en primer plano (`/proc`). La entrada terminfo `cacharrito` se incluye en el repositorio, pero la interfaz todavía exporta `TERM=xterm-256color`. La barra de pestañas se oculta con una sola pestaña (`tab-bar = "auto"`); también admite `always` y `never`. La paleta de comandos y los menús contextuales aún no están en la interfaz. Las actualizaciones solo se gestionan desde instalaciones administradas (el instalador de Windows y el tarball por usuario); el .deb se actualiza con el gestor de paquetes, el AppImage sustituyendo el archivo y las compilaciones desde el código con `git pull` en lugar de mostrar un control muerto.

**Licencia: TBD.** La licencia del proyecto aún no está decidida (cuestión abierta Q2) y todavía no existe un archivo de licencia en el repositorio, así que no se debe asumir permiso de reutilización del contenido. Los proyectos de terceros estudiados o usados conservan sus propias licencias.

Construido con [Rune](https://github.com/anomalyco/rune) de Anomaly (MIT), al que Cacharrito no sustituye. Librerías Rust usadas: `alacritty_terminal` (Apache-2.0), `portable-pty`, `unicode-width`, `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `thiserror`, `bitflags` y `log`. Terminales estudiadas como referencia: Alacritty, kitty, Ghostty, WezTerm, Rio, foot y Konsole. No se ha copiado código fuente de estos proyectos; las notas están en `docs/research/`.

[Toda la documentación](docs/README.md) · [Uso](docs/USAGE.md) · [Configuración](docs/CONFIG.md) · [Atajos](docs/KEYBINDINGS.md) · [Compilación](docs/BUILD.md) · [Arquitectura](docs/ARCHITECTURE.md) · [Plan](docs/PLAN.md) · [Rendimiento](docs/BENCHMARKS.md)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/\">LinkedIn</a></p>
