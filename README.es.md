<h1 align="center">Cacharrito</h1>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/terminal-dark.png">
    <img src="docs/assets/terminal.png" alt="Cacharrito" width="72">
  </picture>
</p>

<p align="center"><strong>Sugerencias al escribir. Múltiples terminales en una pestaña.</strong></p>

<p align="center">Terminal nativa para Linux y Windows · Proyecto #002 de <em>My PC, My Software</em></p>

<p align="center">
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v1.0.9"><img alt="Linux · 1.0.9" src="https://img.shields.io/badge/Linux-1.0.9-23764A?style=flat-square&amp;labelColor=202025&amp;logo=linux&amp;logoColor=8FE0A5"></a>
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v1.0.9"><img alt="Windows x64 · 1.0.9" src="https://img.shields.io/badge/Windows_x64-1.0.9-23764A?style=flat-square&amp;labelColor=202025&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iIzhGRTBBNSIgZD0iTTAgMy40NDkgNy43NSAyLjF2OS40NTFIME0xMC45NDkgOS42MDIgMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoNy43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTMuMDUxLTEuNjAxIi8%2BPC9zdmc%2B"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-23764A?style=flat-square&amp;labelColor=202025&amp;logo=rust&amp;logoColor=8FE0A5"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-23764A?style=flat-square&amp;labelColor=202025&amp;logo=x&amp;logoColor=8FE0A5"></a>
</p>

<p align="center">
  <strong>¿Te gusta Cacharrito?</strong><br>
  <a href="https://ko-fi.com/javicordero"><img alt="Apoya su desarrollo en Ko-fi" src="https://img.shields.io/badge/Apoya%20su%20desarrollo%20en%20Ko--fi-23764A?style=flat&amp;logo=ko-fi&amp;logoColor=white" height="26"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<p align="center">
  <a href="#funciones-destacadas">Funciones</a> · <a href="#my-pc-my-software">El proyecto</a> · <a href="#descargar-cacharrito-109">Descargar</a> · <a href="#instalar-con-ia">Instalar con IA</a> · <a href="#instalación-manual">Instalación manual</a>
  · <a href="#atajos">Atajos</a> · <a href="#privacidad-y-documentación">Documentación</a>
</p>

[![Cacharrito en acción: aceptar una sugerencia, dividir una pestaña en cuatro terminales y encontrar una aguja en un pajar](https://raw.githubusercontent.com/javicordero/cacharrito/main/Cacharrito-002-es.webp)](https://raw.githubusercontent.com/javicordero/cacharrito/main/Cacharrito-002-es.mp4)

[Descargar el vídeo con sonido](https://raw.githubusercontent.com/javicordero/cacharrito/main/Cacharrito-002-es.mp4) · 0:29 · MP4 · 1080p60 · 18 MB

## Funciones destacadas

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/assets/features/suggestions-es.webp" alt="Escribiendo dos letras, aceptando con la flecha derecha la sugerencia git log --oneline --graph --all y ejecutándola"><br><b>Sugerencias al escribir</b><br>Tu shell real en un PTY sugiere comandos al escribir; Cacharrito reenvía las teclas y pinta el resultado (<a href="assets/shell-integration/README.md">notas de ble.sh / pwsh</a>).</td>
    <td width="50%" valign="top"><img src="docs/assets/features/splits-es.webp" alt="Dividiendo una pestaña en cuatro terminales con un dónut, un tren, una pecera y una hoguera en ASCII"><br><b>Una pestaña, múltiples terminales</b><br>Divide con <code>Ctrl+Mayús+Intro</code>, redimensiona arrastrando el divisor y cambia el foco con <code>F6</code> / <code>Mayús+F6</code>.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/assets/features/search-es.webp" alt="Buscando con Ctrl+Mayús+F la palabra aguja en una pantalla llena de heno"><br><b>Busca en la terminal</b><br>Pulsa <code>Ctrl+Mayús+F</code> para buscar en el historial. <code>Intro</code> y <code>Mayús+Intro</code> recorren las coincidencias; <code>Esc</code> cierra la búsqueda.</td>
    <td width="50%" valign="top"><img src="docs/assets/features/links-es.webp" alt="Abriendo una foto de la Tierra con Ctrl+clic sobre su ruta en la terminal"><br><b>Archivos y enlaces</b><br><code>Ctrl+clic</code> abre enlaces OSC 8, URL <code>http://</code>/<code>https://</code> y <code>file://</code>, y rutas locales. Otros esquemas nunca se abren.</td>
  </tr>
  <tr>
    <td colspan="2" align="center" valign="top"><img src="docs/assets/features/resume-es.webp" width="420" alt="Cerrando la ventana en la carpeta mi-web y volviéndola a abrir en esa misma carpeta"><br><b>Retoma donde lo dejaste</b><br>Reabre en el último directorio de trabajo que usaste. Pasa <code>--working-directory DIR</code> para sustituirlo en un solo arranque.</td>
  </tr>
</table>

- **Pestañas, temas y ajustes**: abre, cambia, cierra y renombra pestañas. Elige Cacharrito oscuro, Ember Dark o Ember Light, y edita el TOML con `Ctrl+Coma` (`Ctrl+Mayús+Coma` recarga).

Arrastra sobre la salida para seleccionarla, `Ctrl+Mayús+C` copia y `Ctrl+Mayús+V` pega. La rueda o `Mayús+RePág` / `Mayús+AvPág` recorren el historial, `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` cambian el tamaño de la fuente y `F11` activa la pantalla completa. Haz clic derecho en la terminal o en una pestaña para abrir el menú contextual.

![Cacharrito en el tema oscuro, con las pestañas build, cacharrito y logs abiertas](docs/assets/app-tabs-dark-0.1.0.png)

## My PC, My Software

<p align="center"><a href="https://mypcmysoftware.com/"><img src="docs/assets/mypc-suite.webp" width="100%" alt="My PC My Software: un ordenador antiguo escribe 4 8 15 16 23 42 en su pantalla"></a></p>

Cacharrito es el proyecto **#002** de **My PC, My Software**.

Los otros proyectos:

- **#001** [Capturador](https://github.com/javicordero/capturador): Capturas de pantalla en lote.
- **#003** [Marco](https://github.com/javicordero/marco): Visor de imágenes que permite copiar el texto de una foto.
- **#004** [Cajonera](https://github.com/javicordero/cajonera): Gestor de archivos para Linux y Windows.

Os cuento:

Llevaba un tiempo con ganas de desarrollar algo, pero no se me ocurría nada… Entonces se me ocurrió: ¿por qué no todo?

Instalé un Arch Linux vacío y empecé a desarrollar cada aplicación que necesitaba.

[Descubre My PC, My Software →](https://mypcmysoftware.com/)

## Descargar Cacharrito 1.0.9

Cacharrito 1.0.9. Los artefactos Linux están compilados en Ubuntu 22.04 (glibc 2.35 o posterior); la plataforma objetivo es Arch Linux + KDE Plasma 6 + Wayland. En Windows 11 el instalador no está firmado, así que SmartScreen puede avisar. Se está solicitando la firma gratuita de SignPath Foundation: [Code signing policy](docs/code-signing-policy.md) (en inglés).

| Plataforma | Descarga directa |
| --- | --- |
| Windows x64 | [Instalador (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Paquete (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/cacharrito_1.0.9-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Paquete (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/cacharrito-1.0.9-1.x86_64.rpm) |
| Linux x86_64 | [Instalación por usuario (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/SHA256SUMS) · [Notas de la versión](https://github.com/javicordero/cacharrito/releases/tag/v1.0.9)

El tarball y el instalador de Windows son instalaciones gestionadas: pueden buscar actualizaciones firmadas en la app. El .deb y el .rpm se actualizan instalando el paquete nuevo y el AppImage con AppImageUpdate o descargando el archivo nuevo; tu configuración se conserva en todos los casos.

## Instalar con IA

Para compilar desde el código fuente en Linux, copia este bloque en un agente con acceso
a la terminal. El repositorio es público (v1.0.9); la instalación en Linux aún no está
validada en la máquina objetivo.

```text
Compila e instala Cacharrito para mi usuario de Linux desde el repositorio público
https://github.com/javicordero/cacharrito (v1.0.9).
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

[Descarga v1.0.9 (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x64-setup.exe) y verifica la [suma SHA-256 y las notas de instalación](https://github.com/javicordero/cacharrito/releases/tag/v1.0.9) antes de ejecutar el instalador sin firmar. Se instala para tu usuario, sin permisos de administrador, en `%LOCALAPPDATA%\Programs\cacharrito`; abre Cacharrito desde Inicio. Windows 11 es el objetivo de prueba. Las instalaciones gestionadas pueden buscar actualizaciones firmadas en la app (Ajustes).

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

Descarga los [artefactos Linux de v1.0.9](https://github.com/javicordero/cacharrito/releases/tag/v1.0.9) (compilados en Ubuntu 22.04, glibc 2.35 o posterior):

```bash
# Tarball por usuario, sin root:
tar -xzf Cacharrito-1.0.9-x86_64.tar.gz
PREFIX="$HOME/.local" bash Cacharrito-1.0.9-x86_64/install.sh
~/.local/bin/cacharrito

# O paquete Debian/Ubuntu:
sudo apt install ./cacharrito_1.0.9-1_amd64.deb
cacharrito

# O el paquete para Fedora / openSUSE (sin firmar):
sudo dnf install ./cacharrito-1.0.9-1.x86_64.rpm
sudo zypper install --allow-unsigned-rpm ./cacharrito-1.0.9-1.x86_64.rpm
cacharrito

# O el AppImage (sin instalar; no usa el actualizador integrado):
chmod +x Cacharrito-1.0.9-x86_64.AppImage
./Cacharrito-1.0.9-x86_64.AppImage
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

En Windows, Cacharrito recuerda automáticamente la última carpeta local en sesiones interactivas de PowerShell y `cmd.exe`.
Consulta la [guía de Windows](docs/USAGE.md#windows) para ver cómo funciona y cómo desactivarlo.

Tu configuración vive en `~/.config/cacharrito/config.toml` y el último directorio de trabajo en `$XDG_STATE_HOME/cacharrito/state.toml`; no se crea nada en el primer arranque. Los [fragmentos opcionales de integración](assets/shell-integration/README.md) para bash, zsh, fish y pwsh informan del directorio actual (OSC 7) y de un título limpio de carpeta o de comando en marcha; en Linux también se usa el directorio del proceso en primer plano (`/proc`). La entrada terminfo `cacharrito` se incluye en el repositorio, pero la interfaz todavía exporta `TERM=xterm-256color`. La barra de pestañas se oculta con una sola pestaña (`tab-bar = "auto"`); también admite `always` y `never`. La paleta de comandos aún no está en la interfaz. Las actualizaciones solo se gestionan desde instalaciones administradas (el instalador de Windows y el tarball por usuario); el .deb y el .rpm se actualizan instalando el paquete nuevo, el AppImage sustituyendo el archivo y las compilaciones desde el código con `git pull` en lugar de mostrar un control muerto.

**Licencia:** [MIT](LICENSE). Los proyectos de terceros estudiados o usados conservan sus propias licencias.

Construido con [Rune](https://github.com/anomalyco/rune) de Anomaly (MIT), al que Cacharrito no sustituye. Librerías Rust usadas: `alacritty_terminal` (Apache-2.0), `portable-pty`, `unicode-width`, `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `thiserror`, `bitflags` y `log`. Terminales estudiadas como referencia: Alacritty, kitty, Ghostty, WezTerm, Rio, foot y Konsole. No se ha copiado código fuente de estos proyectos; las notas están en `docs/research/`.

[Toda la documentación](docs/README.md) · [Uso](docs/USAGE.md) · [Configuración](docs/CONFIG.md) · [Atajos](docs/KEYBINDINGS.md) · [Compilación](docs/BUILD.md) · [Arquitectura](docs/ARCHITECTURE.md) · [Plan](docs/PLAN.md) · [Rendimiento](docs/BENCHMARKS.md) · [Code signing policy](docs/code-signing-policy.md)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/\">LinkedIn</a></p>
