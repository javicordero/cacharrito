# Rune desktop guideline candidates from Cacharrito (2026-12-19)
**Question:** does anything built in Cacharrito deserve a place in the Rune desktop guideline — optimisation or otherwise — as a transferable lesson?
**Answer in one paragraph:** yes, a filtered handful. The release profile, measured-before-touching discipline, hot-path allocation rules, safe config saving, explicit byte budgets and a platform-logic test seam transfer to any Rune desktop app. The updater busy-gate and the shell/PTY responsibility boundary are worth recording only as bounded examples. Terminal-specific machinery (KMP by name, ble.sh/pwsh snippets, split ratios, tab rename, ConPTY, OSC 8 plumbing) stays in Cacharrito. Nothing here edits the guideline; section P* gives paste-ready texts for a later, separate session.
**Method and baseline.** Read-only audit. Verified against the tree, not the brief: `git log`/`git show --stat`, `docs/perf/{second-pass,third-pass, memory-size}-2026-12-18.md`, root `Cargo.toml`, and the cited sources. Cacharrito started clean on `main...origin/main` at `7b69780`. Commits checked: `928142c` (research), `f130c6f` (perf strip + measurement notes), `a123225` (core search/links/splits/Windows shell), `a0ca03f` (config/Windows paths), `2cd0810` (UI search/splits/rename/settings/update pill), `7b69780` (docs, themes, shell integration). Rune pin `037b02768f45...` (root `Cargo.toml`). Precision note: the second/third perf passes are *recorded in* `f130c6f`; the code they measure landed in `a123225`/`2cd0810`.
## 1. Where the guideline lives today (inventory, not edited)
The guideline is distributed, not one file. This audit did not modify it.
| Home | Level of detail | Already covers | Gap Cacharrito could fill |
|---|---|---|---|
| `mypc-engineering/standards/rune.md` (Rune norm) | 4 principle bullets only | Pin discipline, keep I/O off UI, bounded queues/memory, real-executable checks, "two consumers before extracting to mypc-platform" | Nothing long-form belongs here; at most one-line obligations (config save, `panic` profile) |
| `mypc-engineering/knowledge/rune/architecture.md` §§1–11 + `revisions/README.md` | Worked lessons: observable problem, exact pin/platform, decision + rejected alternative, origin commit/file, reproducible test, limits (`mypc-engineering/workflows/record-learning.md` format) | Projections (§1–2), input vs presentation (§3), buffer lifecycle (§4), measurement (§5), worker policy (§6), **already Cacharrito:** damage≠clock (§7), row-cost/notification (§8), single-buffer/no phantom producer (§9), per-channel sRGB table (§10) | Perf pass 2–3 items not yet in: literal scan, highlight pointer, OSC ground-state skip, release profile, "no evidence, intact", config persistence (§12 candidate) |
| `mypc-engineering/standards/interfaz.md` | Checklist + bounded case notes | Themes/contrast, keyboard/focus, Enter behaviour, states | External-link opening from generated content (allowlist) — small example only |
| `mypc-engineering/standards/distribucion.md` + `standards/rune-updater/README.md` | Release checklist per platform/channel | Managed-install paths, `.bin` signed channel, system packages excluded, Ed25519 per repo, Windows Inno pattern | UI-side contract is *already* in `mypc-platform/rune-updater/README.md` §Contrato 4 (check busy state, `restart()` only if helper launched, no PTY kill in terminals). Cacharrito adds only the concrete busy signal (OSC 133) |
| `mypc-engineering/standards/rendimiento/README.md` | Cataloguing protocol for published series | Same machine profile, `samples` arrays, method/conditions fields | Decision rule for *adopting/rejecting* a change under load variance is implicit; Cacharrito pass 2–3 makes it explicit |
| Upstream Rune checkout (`~/.cargo/git/checkouts/rune-*/037b027/`) | `docs/memory.md`, `docs/rust-best-practices.md`; no updater there | — | `rune-updater` is a mypc-platform contract (its README cites OpenCode Rune `features/updater` as reference), not an Anomaly guideline. Do not attribute it to Rune upstream |
Caveat for whoever pastes: in the working tree audited here, `mypc-engineering/standards/distribucion.md` is **untracked** (`??`) amid other pre-existing mypc changes not made by this session. Confirm its status before treating it as committed guideline.
## 2. Candidates: verdict, destination, evidence
| # | Candidate | Verdict | Destination | Evidence (verified) |
|---|---|---|---|---|
| C1 | **Release profile: `strip=true`; thin LTO and `panic=abort` rejected with numbers** | **Include (norm)** | `distribucion.md` release checklist + one line in `standards/rune.md`; detail note in `architecture.md` §5 | `f130c6f`: strip 77,311,944 → 60,420,488 B (**−21.8 %**, `memory-size-2026-12-18.md`); thin LTO −322,896 B (**−0.53 %**), no interleaved runtime gain, one-crate rebuild 20.70 s → 287.01 s, full 696.92 s (`third-pass-2026-12-18.md`); root `Cargo.toml` keeps only `strip=true` with that rationale. `panic=abort` rejected on source: pinned `rune-core` uses `catch_unwind` pervasively (`task/pool.rs`, `reply.rs`, `queue.rs`, `lazy.rs` at `037b027`) |
| C2 | **Measure first; "no evidence, intact"; distrust absolutes under load** | **Include (norm)** | `architecture.md` §5 addendum + `rendimiento/README.md` decision rule | `third-pass`: `format!` UI keys ≈25 ns each (25 keys/frame ≈0.6 µs vs 0.9–2.0 ms frame) left intact; row-memo clones intact; a first thin-LTO probe reading 10–15 % slower was *disproved* by interleaved re-run. `second-pass`: host load 18→6, absolutes declared non-comparable, only back-to-back pairs claimed |
| C3 | **Hot-path allocation discipline, scoped by frequency** (decimal encoding on the stack; no `format!`/regex recompile per keystroke or per cell) | **Include (norm, scoped)** | `architecture.md` §§4–5 / §8 | `a123225`, `crates/cacharrito-core/src/session/encoder.rs:111-118`: "the only allocation is the returned Vec"; `push_decimal` into `[u8; 12]` stack buffer for xterm modifiers and Kitty/SGR-mouse (production code; `format!` only in tests). Encoder measured 36–68 ns/event (pass 2). **Scope limit from C2:** few `format!` keys per *frame* measured negligible and kept — the rule bites per *event/cell/row*, not per frame |
| C4 | **Literal search without regex recompilation; sorted-range pointer walk for highlights** | **Include as example** | `architecture.md` §8 (beside row costs) | `a123225` `vt/view.rs:371-452` literal KMP scan streaming the grid once vs engine DFA walk; `2cd0810` `ui/terminal.rs` advancing highlight pointer. Pass 2 medians, same harness: sparse needle 22.5 → 12.0 ms, at-cap "e" 17.0 → 3.1 ms, incremental typing 141 → 63–77 ms; `paint_spans` 100 highlights 233 → 48 µs/row (baseline 41). Equivalence battery: 35 cases + 3 case-folding exceptions bail out to DFA |
| C5 | **Config save: validated, atomic (temp+rename in same dir), one `.bak`, comments/unknown keys preserved; newer schema = read-only; UI delegates to the config crate; hot-reload keeps last-known-good** | **Include (norm)** | New `architecture.md` §12 "Persistencia"; one-liner in `standards/rune.md` | `a0ca03f` `crates/cacharrito-config/src/loader/save.rs` (header states the contract; `preserves_comments_unknown_keys_and_keeps_one_backup`, `refuses_newer_schema_and_leaves_the_file_untouched`); `loader/mod.rs` `newer_schema_marks_read_only`; `schema/mod.rs` newer-schema warning; `watch/mod.rs` debounce + last-known-good; `2cd0810` `crates/cacharrito/src/ui/settings.rs:8` delegates every save to `cacharrito_config::save` |
| C6 | **Explicit budgets in bytes, not only counts, for retained buffers** | **Include (principle)** | `architecture.md` §4 (buffer lifecycle) | `memory-size`/`third-pass`: scrollback `min(10_000 lines, 64 MiB/pane ÷ (cols × 24 B))`, hard max 100,000; one full 200×50 pane ≈51.7 MB VmRSS (inside budget), idle pane ≈1.3 MB; `SEARCH_MATCH_LIMIT = 10_000` matches ≈320 KiB payload (`crates/cacharrito-core/src/lib.rs:816`). A line count alone does not bound RAM at wide columns |
| C7 | **Test other-OS platform logic on any host via a pure seam**: inject env getter + `bool windows` into the resolver | **Include (norm)** | `architecture.md` (testing) / `standards/rune.md` | `a0ca03f` `crates/cacharrito-config/src/paths/mod.rs:13,21` `discover_platform(get, cfg!(windows))`; Linux-host tests call it with `true` and fake `%APPDATA%`/`%LOCALAPPDATA%` maps (lines 163, 249–331). Same pattern family: `pty/shell.rs` `parse_command_line_rules` quoting tests run anywhere |
| C8 | **Updater UI: pill only when `ready()` on a managed install; `restart()` gated on no work in progress; pending state while busy** | **Include as example only — do not duplicate the contract** | Example under `distribucion.md` "Actualizador"; contract stays in `mypc-platform/rune-updater/README.md` pt. 4 | `2cd0810` `ui/app.rs:816-840` (idle → `rune_updater::restart()`, busy → pending + `Action::OnQuit(true)`, re-checked in poll), `2657-2662` `update_pill_visible(ready().is_some())`, `2735` busy = OSC 133 prompt marks (`PromptMark`, `panes_idle`); `mypc-platform/rune-updater/src/lib.rs:80,83,292` (`status`/`ready`/`restart`; source builds have no key/feed → `None` → no pill). Generalisable kernel: *never restart over in-progress work* — the busy signal is app-specific |
| C9 | **Shell owns the line editor; the terminal host only forwards keys faithfully** (ble.sh/PSReadLine paint suggestions; app installs nothing, edits no rc files) | **Include as bounded example, NOT verified norm** | `architecture.md` short note, state *limited/experimental* | `7b69780` `assets/shell-integration/README.md:93-98` ("never installs ble.sh… never edits your rc files"; Alt+Right reaches ble.sh word-wise) and `docs/research/autocomplete-suggestions.md:410,475`. **Evidence limit:** ble.sh and pwsh were *not installed* on the writing host (README:98); E3a/E3b observation gates still pending. Record as hypothesis with that limit, per `record-learning.md` states |
| C10 | **Opening content-generated links: explicit OSC 8 wins over plain-text detection; allowlist schemes (`http/https/mailto/file`); gesture consumed even when scheme refused** | **Include as example (low)** | `interfaz.md` (interaction/security) | `a123225` `vt/links.rs` + `2cd0810` `ui/app.rs:969-1045` (`open_link_at`, `open_uri` allowlist; tests `ctrl_click_never_opens_forbidden_schemes...`). Transferable kernel: anything a document/screen generates that reaches `open_url`/`open_path` needs a scheme allowlist |
| C11 | Split panes 50/50 + per-pane damage; tab rename; ConPTY; pwsh/ble snippets verbatim; KMP by name | **Do not include (as guideline)** | — (stay in Cacharrito) | Per-pane damage `ui/app.rs:547 absorb_damage_for` is an application of existing §9, not a new lesson; 50/50 is a product default (`layout.rs` allows a ratio range); rename is tab-bar UI (`ui/tabs.rs:85-96`); ConPTY/snippet text is terminal plumbing. See §5 |
## 3. Paste-ready texts (Spanish, guideline tone; no session references)
**P1 — release profile** (`distribucion.md` checklist / `standards/rune.md`):
> Perfil release de Rune: activa `strip = true` y mide el tamaño antes/después con el mismo árbol.
> En Cacharrito (pin `037b027`) ahorró el 21,8 % sin cambiar el runtime. No adoptes LTO ni
> `panic = "abort"` por defecto: LTO thin ahorró solo el 0,53 % y multiplicó el rebuild
> incremental (~21 s → ~287 s a jobs=2) sin ganancia medida; `panic = "abort"` convierte en
> abort los `catch_unwind` de `rune-core` y cambia su semántica de fallos. Re-mide en cada app.
**P2 — measure-or-leave-intact** (`architecture.md` §5):
> Antes de tocar un camino sospechoso, mídelo en el mismo host y sesión, en pares A/B alternados.
> Si la varianza de carga supera el efecto esperado, entrelaza las variantes y no uses absolutos.
> Si la sonda no encuentra evidencia, déjalo intacto y registra el número que lo descarta.
> En Cacharrito, unos 25 `format!` de claves por frame (~0,6 µs) quedaron intactos frente a
> frames de 0,9–2,0 ms; una primera sonda de LTO «10–15 % más lenta» se desmintió al entrelazarla.
**P3 — hot-path allocations** (`architecture.md` §§4–5):
> En caminos por evento, tecla o fila evita `format!`, `String` y recompilar expresiones por unidad:
> codifica decimales en un búfer de pila y recorre intervalos ordenados con un puntero que avanza,
> no con un escaneo por celda. La regla se aplica por frecuencia × unidad, no por frame: pocas
> asignaciones por frame pueden ser mediblemente irrelevantes; la misma asignación repetida por
> cada evento o fila no. Mide antes de prohibir.
**P4 — literal search / highlights example** (`architecture.md` §8):
> Ejemplo (Cacharrito, pin `037b027`): la búsqueda literal frecuente no recompila una regex por tecla;
> lleva el texto en la consulta y escanea el contenido una sola vez en directo, con tope de resultados,
> y reserva el autómata DFA para consultas regex. El resaltado recorre los rangos ordenados con un
> puntero que avanza. Equivale verificar con batería de casos (saltos de línea, glifos anchos,
> combinantes, límites) antes de cambiar el camino.
**P5 — config persistence** (new `architecture.md` §12):
> Guarda la configuración desde el crate dueño del esquema, nunca con una escritura directa desde la UI:
> valida las ediciones, migra si hace falta, fusiona solo los valores tocados sobre el documento leído
> (comentarios y claves desconocidas sobreviven), deja una copia `.bak` y publica con temporal en el
> mismo directorio + renombrado. Un fichero con esquema más nuevo que el soportado se abre en solo
> lectura y nunca se sobrescribe; un error de guardado deja el original intacto.
> El hot-reload conserva la última configuración válida (last-known-good) ante un cambio roto.
**P6 — byte budgets** (`architecture.md` §4):
> Acota cada búfer retenido con dos topes: número de elementos y presupuesto en bytes.
> Un tope por líneas no acota la RAM si el coste por elemento depende del ancho (en Cacharrito,
> `min(10 000 líneas, 64 MiB ÷ (columnas × 24 B))` por panel). Declara el coste estimado por unidad
> y verifica el caso lleno: en reposo, un panel vacío casi no debe costar.
**P7 — platform seam** (`architecture.md`, tests):
> Para probar rutas o parseo de otro sistema operativo en cualquier host, separa la decisión pura de
> la lectura del entorno: inyecta un getter de variables y un `bool` de plataforma en la función
>resolutora y testéala con mapas falsos `%APPDATA%`/`%LOCALAPPDATA%` desde Linux.
> Deja `cfg!(windows)` en el único punto de composición. Así, el CI de Linux cubre la lógica de
> Windows sin un host Windows.
**P8 — updater busy-gate example** (`distribucion.md`, example under the existing contract):
> Ejemplo de consumo del contrato `rune-updater` (no lo sustituyas): la píldora «Actualizar» solo
> aparece si `ready()` devuelve versión en una instalación gestionada (`status()`/`ready()` son
> `None` en builds de fuente: sin píldora). Al pulsar, si la app tiene trabajo en curso —en Cacharrito,
> algún panel fuera de prompt según las marcas OSC 133— la actualización queda pendiente y
> deshabilitada; se aplica con `restart()` en cuanto no queda trabajo, o al salir
> (`Action::OnQuit`). En builds sin señal de «ocupado», difiere la instalación a la salida normal.
**P9 — shell/PTY boundary, limited** (`architecture.md` note, state: limited):
> En un host de terminal, la aplicación no reimplementa el editor de línea de la shell: deja pasar
> las teclas fielmente (incluidos modificadores) y la sugerencia la pinta el editor de la shell
> (ble.sh en Bash, predictor de PSReadLine en pwsh). La aplicación no instala plugins ni edita
> rc files. Limitado: pendiente de observación con ble.sh/pwsh reales en el pin (`037b027`).
**P10 — external links example** (`interfaz.md`):
> Todo enlace que el contenido genere y acabe en `open_url`/`open_path` pasa una lista de esquemas
> permitidos (`http`, `https`, `mailto`, `file`); el resto no se abre. Un enlace explícito del
> contenido (p. ej. OSC 8) tiene prioridad sobre la detección en texto plano del mismo punto,
> y el gesto se consume aunque el esquema sea rechazado, para no seleccionar ni enviar la tecla.
## 4. Anti-patterns the guideline should forbid explicitly
1. **Per-event/per-row work without a measurement.** Recompiling a regex per keystroke,
   `format!` per encoded event, or scanning every highlight range for every cell — and, symmetrically,
   "optimising" a measured-negligible path (P2/P3). The ban is on unmeasured hot paths, in both directions.
2. **Parallel platform systems instead of the shared crates.** A second updater of your own when
   `rune-updater` fits, or config written straight from the UI with `fs::write`, bypassing validation,
   atomic rename, `.bak`, comment preservation and newer-schema read-only (P5/P8). One owner for
   updates, one owner for persistence.
## 5. Discarded, and why
- **ble.sh / pwsh snippet contents, KMP by name, OSC 7/133 plumbing, ConPTY, link detection
  heuristics** — terminal machinery. Only the responsibility boundary (P9) and the scheme allowlist
  (P10) generalise; the rest would bloat the guideline with one app's protocol details.
- **Split panes 50/50, divider drag, tab rename, search-bar UI, settings panel layout** — product UI.
  Per-pane damage is §9 applied, not new. Rename (2cd0810, `ui/tabs.rs`) is ordinary Rune widget work.
- **A blanket "never `format!`" rule** — contradicted by Cacharrito's own measurement (≈25 ns/frame key;
  P2). Frequency × unit is the rule (P3).
- **A new updater norm** — duplicates `mypc-platform/rune-updater/README.md` contract pt. 4 and
  `distribucion.md`. Only the busy-signal example (P8) is new. Note Cacharrito hand-rolls its pill
  button; check `rune_updater::pill!` compatibility at the active pin before recommending either shape.
- **Lessons already in the guideline** (§§7–10: damage≠clock, row costs, single-buffer producer,
  sRGB channel table) and generic advice already in `standards/rune.md` (pin discipline, bounded
  queues) — cross-reference, don't re-add.
- **Absolute perf numbers as universal constants** — Arch-host, shared/load-varying, app-specific
  (rule already in §5 and `standards/rendimiento/README.md`); cite them only as Cacharrito evidence.
## 6. Top 5 that do enter
1. **Release profile with numbers** — strip −21.8 % free; thin LTO −0.53 % at ~14× rebuild cost, no
   runtime gain; `panic=abort` forbidden while `rune-core` uses `catch_unwind` (C1/P1).
2. **Measure first, "no evidence, intact"**, interleaved A/B under load variance (C2/P2).
3. **Config persistence contract** — validated, atomic, `.bak`, comments preserved, newer schema
   read-only, last-known-good hot-reload, UI delegates to the config crate (C5/P5).
4. **Hot-path allocation rule, scoped by frequency** — stack decimal encoding, pointer-walk ranges,
   no regex/`format!` per event or cell (C3+C4/P3/P4).
5. **Byte budgets + platform test seam** — dual count/byte caps for retained buffers; pure
   `(getter, bool)` platform resolvers testable on any host (C6+C7/P6/P7). *Record-learning hygiene if pasted later:* create/update §12 + the §5/§8 addenda in `knowledge/rune/architecture.md` with origin `cacharrito` `037b027`, commits `f130c6f`/`a123225`/`a0ca03f`/`2cd0810`, and refresh the `037b027 · cacharrito` entry in `revisions/README.md` (still pointing at `f98ac76`).
