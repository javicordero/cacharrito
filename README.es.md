# Mandao

**Un emulador de terminal nativo en Rust con la interfaz dibujada por Rune.**

Mandao es el proyecto **#002** de _«nothing installed. time to build.»_ de Javier Cordero. Se
desarrolla con [Rune](https://github.com/anomalyco/rune), el framework de interfaz de Anomaly:
un único proceso Rust, sin Electron y sin runtime web. La plataforma objetivo es Arch Linux +
KDE Plasma 6 + Wayland; Windows 11 + WSL2 Arch es el entorno de desarrollo.

[English](README.md) · [Documentación](docs/README.md) · [Arquitectura](docs/ARCHITECTURE.md) · [Plan](docs/PLAN.md)

## Estado

> **Pre-alfa: implementación temprana.** El workspace de Cargo con tres crates ya existe (M0
> hecho) y compila en Windows MSVC. El núcleo VT, la capa PTY/sesiones y la configuración están
> implementados (M1-M4, M8; suites de aceptación de M2/M3 aún pendientes); la interfaz Rune
> dibuja una superficie de terminal sobre un PTY real, con escenas reproducibles para capturas
> headless (M5). Pestañas/divisiones, ajustes, menús y el resto de la interfaz siguen
> pendientes.

| Área | Estado |
|---|---|
| Arquitectura y ADRs | Arquitectura v1 conciliada; `docs/ARCHITECTURE.md` + 4 ADRs |
| Plan de implementación | `docs/PLAN.md` (M0-M13, oleadas paralelas, puerta de release) |
| Código / workspace | Workspace de tres crates (`mandao-core`, `mandao-config`, `mandao`); núcleo, PTY/sesiones, config y superficie de terminal Rune implementados |
| Compilación y tests | Compila en Windows MSVC y WSL2 Arch; `cargo test --workspace`, `cargo fmt --all --check` y `cargo clippy` pasan en ambos (336 tests en Windows, 337 en WSL2 Arch, verificado el 2026-12-12) |
| Benchmarks | Solo línea base y arnés en los hosts de desarrollo; sin números de la máquina objetivo (ver [docs/BENCHMARKS.md](docs/BENCHMARKS.md)) |
| Licencia | **TBD** (cuestión abierta Q2; se recomienda MIT) |
| Revisión de Rune | Fijada a `037b027` por git; confirmación final de Q1 pendiente |

## Pendiente

- Q1: confirmación final de la revisión de Rune y su conjunto de forks (el workspace fija `037b027`).
- La licencia del proyecto es **Q2** (TBD; se recomienda MIT).
- Implementación restante: suites de aceptación de M2/M3, el resto de M6 (portapapeles, selección, búsqueda en la interfaz), M7 (pestañas/divisiones), M9 (ajustes) y M10 (menú/enlaces), más la puerta de release de M12.
- Validación en la máquina real Arch Linux + KDE Plasma + Wayland (WSLg no es suficiente).
- Datos de benchmark de la máquina objetivo; la línea base de los hosts de desarrollo no es una medición del producto.

## Qué pretende ser Mandao

- Una terminal que sustituya a Kitty en el trabajo diario: primero corrección VT, después latencia y después funcionalidades.
- Un proceso Rust nativo cuya interfaz completa (ventana, texto, pestañas, ajustes) dibuja Rune.
- Una interfaz bilingüe (inglés por defecto, español disponible) con la identidad «Ember & Ink».
- Segura ante salida no confiable: lecturas OSC 52 denegadas, enlaces que nunca se abren solos y cargas con límite.

### Previsto para la v1

Núcleo VT y PTY; sesiones, pestañas y divisiones; scrollback; selección y portapapeles;
búsqueda; soporte básico del teclado Kitty; modos de ratón, foco y pegado; OSC 7/8/52/133;
configuración TOML con temas y recarga en caliente; interfaz en inglés/español; página básica
de ajustes; menú contextual; entrada de escritorio, icono y terminfo; scripts de instalación y
PKGBUILD.

### Fuera de la v1

Daemon de sesiones con attach/detach; bloques de comandos; bidi/RTL; gráficos sixel o Kitty;
plugins; multi-ventana; Windows como plataforma de producto; resurrección de procesos.

## Compilación

Los requisitos y la preparación de cada host están en [docs/BUILD.md](docs/BUILD.md). Desde la
raíz del repositorio:

```sh
cargo check -p mandao-core -p mandao-config
cargo check -p mandao
cargo test --workspace
cargo fmt --all --check
cargo clippy -- -D warnings
cargo deny check
```

El toolchain está fijado a Rust **1.99.1** (`rust-toolchain.toml`, edición 2024) y Rune es una
dependencia git fijada con su correspondiente conjunto `[patch.crates-io]`; `Cargo.lock` es la
fuente de verdad.

## Ejecución

`cargo run -p mandao` abre la ventana Rune con un panel de terminal que ejecuta tu shell
sobre un PTY real. Las capturas headless usan las herramientas de Rune (`--list-scenes`,
`--snap --scene <nombre>`, `--headless`). El resto de la CLI está previsto; ver
[docs/USAGE.md](docs/USAGE.md) y [docs/CONFIG.md](docs/CONFIG.md).

## Tests

`cargo test --workspace` pasa en Windows MSVC: config, librería del núcleo, integración VT
(incluidas las grabaciones de referencia de Alacritty), integración PTY y las suites de
interfaz/i18n de mandao. El plan exige que pase en Windows MSVC y en WSL2 Arch, con tests
deterministas que no necesiten una sesión de escritorio; ya pasa en ambos (336 tests en Windows
MSVC y 337 en WSL2 Arch, verificado el 2026-12-12; la diferencia son tests condicionados por
plataforma). El fuzz y el resto del arnés de M12 están en M12 del plan.

## Estructura del repositorio

Actual:

```text
mandao/
├─ crates/
│  ├─ mandao-core/      # VT, Unicode, OSC, PTY, sesiones, codificación de entrada (sin Rune)
│  ├─ mandao-config/    # esquema TOML, merge, temas, atajos (sin Rune)
│  └─ mandao/           # interfaz Rune, CLI y cableado
├─ assets/              # iconos, entrada de escritorio, terminfo, integración de shell, temas
├─ packaging/arch/      # plantilla PKGBUILD (sin publicar)
├─ scripts/             # instalación/desinstalación/bench
└─ docs/                # arquitectura, ADRs, investigación, plan y documentación de uso
```

Estructura objetivo (según la arquitectura; todavía faltan directorios por crear):

```text
mandao/
├─ crates/
│  ├─ mandao-core/      # VT, Unicode, OSC, PTY, sesiones, codificación de entrada (sin Rune)
│  ├─ mandao-config/    # esquema TOML, merge, temas, atajos (sin Rune)
│  └─ mandao/           # interfaz Rune, CLI y cableado
├─ locales/{en,es}/     # catálogos de mensajes embebidos (estructura objetivo)
├─ assets/              # iconos, entrada de escritorio, terminfo, temas, integración de shell
├─ packaging/arch/      # PKGBUILD
├─ scripts/             # instalación/desinstalación/bench
├─ tests/ · benches/
└─ docs/
```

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
recomienda MIT). Todavía no existe un archivo de licencia en el repositorio, así que no se debe
asumir permiso de reutilización del contenido. Los proyectos de terceros estudiados o usados
conservan sus propias licencias.

## Créditos

- [Rune](https://github.com/anomalyco/rune) de Anomaly (MIT): el framework de interfaz con el que se construye Mandao. Mandao no sustituye a Rune.
- Terminales estudiadas como referencia: Alacritty, kitty, Ghostty, WezTerm, Rio, foot y Konsole, además de su documentación y sus suites de test.
- Librerías Rust usadas o evaluadas: `alacritty_terminal` (Apache-2.0), `portable-pty`, `vte`, `unicode-width`, `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `notify`.

No se ha copiado código fuente de estos proyectos: sus mecanismos y comportamiento se
estudiaron en el código y la documentación, y la implementación de Mandao es código propio
contra interfaces documentadas. Las notas por proyecto están en `docs/research/`.