# 15. VT/ANSI emulation and Unicode semantics

**Project:** Cacharrito (#002) · **Type:** research report · **Date:** 2026-12-11
**Question:** which ANSI/VT and Unicode semantics must Cacharrito implement to be a credible Kitty replacement, what do existing Rust crates cover, and how is it tested?

Everything below belongs in a UI-agnostic terminal core (`cacharrito-core`) that Rune renders. No Rune API is assumed here.

**Method:** the sources were checked out on 2026-12-11 in `C:\Users\Usuario\AppData\Local\Temp\opencode\research\vt-unicode` and inspected directly: alacritty (0.26.1-dev), the `vte` crate (0.15), kitty (with `versionadded 1.0.0` bidi docs), GNOME VTE, libvterm, vttest, esctest, terminal-wg specifications, `unicode-width` and `unicode-segmentation` (1.14.0). No Cacharrito file was modified.

---

## 0. Recommendation

1. **Parser:** use `vte` 0.15 (`std` + `ansi`) as the escape parser and write our own screen model. The parser is the commodity; screen semantics, input encoding and Kitty extensions are where parity is won.
2. **Unicode:** `unicode-segmentation` 1.14 (UAX #29) + `unicode-width` 0.2, but always compute width **per grapheme cluster** through one Cacharrito function with an explicit policy (§7.3). Never store a cluster wider than the cells reserved for it.
3. **v1 scope:** everything marked **P0** in §10. It is the set required for shells, tmux, editors, pagers, `git`, `fzf`, `htop`, Neovim/Helix and Kitty-style key handling.
4. **Testing:** kitty's JSON test data + libvterm + alacritty ref tests in CI; vttest and esctest manually in a real PTY (§9).
5. **Not v1:** bidi/RTL, Kitty graphics, sixel, iTerm2 images, text sizing. Design the line/cell model so they can be added without rewriting the grid.

---

## 1. Stream and parser layer

Cacharrito needs the VT500-series state machine documented by Paul Williams: `ground`, `escape`, `escape_intermediate`, `csi_entry`, `csi_param`, `csi_intermediate`, `csi_ignore`, `dcs_entry`, `dcs_param`, `dcs_intermediate`, `dcs_passthrough`, `dcs_ignore`, `osc_string`, `sos_pm_apc_string`.

Requirements:

- **UTF-8 decoding** with replacement of malformed input by U+FFFD (overlongs, surrogates, > U+10FFFF, truncated sequences at read boundaries).
- **7-bit and 8-bit C1.** In UTF-8 mode (the default) 0x80–0x9F bytes are UTF-8 continuation bytes: a C1 control only exists as `C2 80`…`C2 9F` and must not be executed as a control. 0x9B as a raw byte is only CSI when the terminal is in a non-UTF-8 (8-bit) mode. The `vte` crate documents that it "only supports 7-bit codes"; Cacharrito should accept `ESC [` always and 8-bit C1 only in a legacy mode.
- **OSC** terminated by BEL (0x07) or ST (`ESC \`); **DCS** only by ST; **APC/PM/SOS** consumed until ST and ignored (APC is used by Kitty graphics, later).
- **Parameters:** up to 32 numeric params, colon sub-params, private markers `? > < = !`, intermediates 0x20–0x2F, final byte 0x40–0x7E. Defaults: omitted/zero usually means 1 for CSI movement counts; `CSI m` with no params is SGR 0.
- **Bounds and timeouts (security):** cap OSC payloads (e.g. 8 MiB for OSC 52/8, 1 MiB for the rest), cap DCS, drop unterminated strings after a timeout, and bound synchronized-output (2026) to a timeout (the `vte` `Processor` already implements a sync timeout). The `vte` parser has a 1 KiB OSC buffer in `no_std` and an uncapped `Vec` with `std`, so Cacharrito must impose its own cap.

**C0 controls:** NUL (ignored), BEL, BS, HT, LF, VT (treated as LF), FF (treated as LF), CR, SO, SI, CAN/SUB (abort sequence), ESC, DEL (ignored).
**C1 (7-bit equivalents):** IND `ESC D`, NEL `ESC E`, HTS `ESC H`, RI `ESC M`, SS2 `ESC N`, SS3 `ESC O`, DCS `ESC P`, SPA `ESC V`, EPA `ESC W`, SOS `ESC X`, DECID `ESC Z`, CSI `ESC [`, ST `ESC \`, OSC `ESC ]`, PM `ESC ^`, APC `ESC _`.

---

## 2. CSI control functions

Grouped by family. "P0/P1/P2" is defined in §10.

| Sequence | Name / meaning | Priority |
|---|---|---|
| `CSI A/B/C/D` | CUU/CUD/CUF/CUB: cursor up/down/forward/back | P0 |
| `CSI E/F` | CNL/CPL: next/previous line | P0 |
| `CSI G` / `` CSI ` `` | CHA/HPA: absolute column | P0 |
| `CSI H` / `CSI f` | CUP/HVP: absolute position | P0 |
| `CSI d` / `CSI e` | VPA/VPR: absolute/relative row | P0 |
| `CSI I` / `CSI Z` | CHT/CBT: forward/back tab | P0 |
| `CSI J` | ED: erase display (0 below, 1 above, 2 all, 3 scrollback) | P0 |
| `CSI K` | EL: erase line (0 right, 1 left, 2 all) | P0 |
| `CSI @` / `CSI P` | ICH/DCH: insert/delete characters | P0 |
| `CSI X` | ECH: erase characters | P0 |
| `CSI L` / `CSI M` | IL/DL: insert/delete lines | P0 |
| `CSI S` / `CSI T` | SU/SD: scroll up/down | P0 |
| `CSI b` | REP: repeat last graphic character | P1 |
| `CSI h` / `CSI l` | SM/RM: ANSI modes (IRM 4, LNM 20) | P0 |
| `CSI ? h` / `CSI ? l` | DECSET/DECRST: private modes (§3) | P0 |
| `CSI $ p` / `CSI ? $ p` | DECRQM: request mode (apps query 2026/2027) | P0 |
| `CSI r` | DECSTBM: top/bottom margins | P0 |
| `CSI s` / `CSI u` | SCOSC/SCORC (also DECSLRM when mode 69 is set) | P0 |
| `ESC 7` / `ESC 8` | DECSC/DECRC: save/restore cursor + attributes + charset | P0 |
| `CSI ! p` | DECSTR: soft reset | P0 |
| `CSI g` | TBC: clear tab stop (0 current, 3 all); HTS is `ESC H` | P0 |
| `CSI m` | SGR (§5) | P0 |
| `CSI n` / `CSI ? n` | DSR/DECDSR: 5 (ok), 6 (CPR), ?6 (DECXCPR), ?15, ?25, ?26, ?53, ?55, ?62, ?63, ?75, ?85, ?996 (color scheme) | P0 (996 P2) |
| `CSI c` / `CSI > c` | DA / DA2 (primary/secondary device attributes) | P0 |
| `CSI = c` | DA3 (tertiary) | P2 |
| `CSI > q` | XTVERSION: terminal name/version | P1 |
| `CSI Ps SP q` | DECSCUSR: cursor style (block/underline/bar, blink) | P0 |
| `CSI $ q` | DECRQSS: request selection/status (SGR, margins, cursor style) | P1 |
| `CSI + q` | XTGETTCAP: terminfo capability query (hex-encoded) | P1 |
| `CSI t` | XTWINOPS: text-area size report, title stack, resize | P1 |
| `CSI i` | MC: media copy | P2 |
| `ESC # 8` | DECALN: screen alignment test | P1 |

Responses must be plausible to applications: primary DA should look like a VT220-class terminal (e.g. `CSI ? 1 ; 2 c` plus extensions), DA2 must identify the terminal, and CPR must respect origin mode and margins.

---

## 3. Modes (ANSI and DEC private)

| Mode | Meaning | Notes | Priority |
|---|---|---|---|
| 1 | DECCKM | Application cursor keys (`SS3 A` instead of `CSI A`) | P0 |
| 3 | DECCOLM | 80/132 columns; clears screen | P2 (xterm disables by default) |
| 5 | DECSCNM | Reverse video screen | P2 |
| 6 | DECOM | Origin mode (cursor relative to margins) | P0 |
| 7 | DECAWM | Autowrap | P0 |
| 12 | Cursor blink | | P1 |
| 25 | DECTCEM | Show/hide cursor | P0 |
| 47 | Alternate screen (no cursor save) | Compatibility with old apps | P0 |
| 1047 | Alternate screen variant | Compatibility; no save/clear guarantee | P0 |
| 1048 | Save/restore cursor | | P0 |
| 1049 | Save cursor + alternate screen + clear | The one `smcup` uses | P0 |
| 1000 | Mouse press/release | X10-style `CSI M Cb Cx Cy` | P0 |
| 1002 | Button-event mouse | Motion while button held | P0 |
| 1003 | Any-event mouse | All motion | P0 |
| 1004 | Focus in/out | `CSI I` / `CSI O` | P0 |
| 1005 | UTF-8 mouse coordinates | Deprecated | P2 |
| 1006 | SGR mouse | `CSI < b ; x ; y M` / `m` | P0 |
| 1007 | Alternate scroll | Wheel → arrow keys on alternate screen | P1 |
| 1015 | urxvt mouse | `CSI b ; x ; y M` | P1 |
| 1016 | SGR pixel mouse | Pixel coordinates | P2 |
| 2004 | Bracketed paste | `CSI 200 ~` … `CSI 201 ~` | P0 |
| 2026 | Synchronized output | Begin/end update, bounded timeout | P0 |
| 2027 | Grapheme clustering | Informational; `DECRQM` reports 1 | P1 |
| 2031 | Color-scheme updates | Plus DSR 996/997 | P2 |

Semantics that bite:

- **1049** saves cursor and clears the alternate buffer on entry; **47/1047** just switch buffers. Apps and tmux mix them; implement all four with xterm semantics and keep separate cursor state.
- **Origin mode** changes CUP/CPR and makes the cursor unable to leave the margins. DECSTBM resets the cursor to home.
- **Autowrap** needs a *pending wrap* flag: writing in the last column leaves the cursor there; the next printable wraps. Wide characters in the last column wrap **before** drawing (xterm).
- **Synchronized output** must never freeze the UI: end the update on timeout even if `CSI ? 2026 l` never arrives.

### Kitty keyboard protocol (not a numbered mode)

| Sequence | Meaning |
|---|---|
| `CSI > flags u` | Push flags on the stack (0 if omitted) |
| `CSI < n u` | Pop `n` entries (1 if omitted); empty stack resets |
| `CSI = flags ; mode u` | Set flags: mode 1 replace, 2 union, 3 difference |
| `CSI ? u` | Query; reply `CSI ? flags u` |

Flags: bit 0 disambiguate, bit 1 report event types, bit 2 report alternate keys, bit 3 report all keys as escape codes, bit 4 report associated text. Main and alternate screens have **independent stacks**. Also support xterm's `modifyOtherKeys` (`CSI > 4 ; n m`, query `CSI ? 4 m`). Kitty's docs define the full `CSI code ; modifiers:event-type ; text u` encoding.

---

## 4. OSC

| OSC | Meaning | Notes | Priority |
|---|---|---|---|
| 0 / 1 / 2 | Title + icon / icon / title | Cap length; sanitize control chars | P0 |
| 4 ; c ; spec | Set/query palette entry `c` | Query with `?` → `OSC 4 ; c ; rgb:rr/gg/bb ST` | P0 |
| 104 ; c | Reset palette entry (all if omitted) | | P0 |
| 7 ; file://host/path | Current working directory | Used by shell integration | P0 |
| 8 ; params ; URI | Hyperlink start; `OSC 8 ; ; ST` ends | Never auto-open; cap URI | P0 |
| 10 / 11 / 12 | Foreground / background / cursor color (set or `?` query) | Reply `rgb:rrrr/gggg/bbbb` | P0 |
| 110 / 111 / 112 | Reset 10 / 11 / 12 | | P0 |
| 52 ; c ; base64 | Clipboard; `?` reads | Selection chars `c`, `p`, `s`, 0–7; policy + size cap | P0 |
| 133 ; A/B/C/D | Semantic prompt marks (prompt start, command start, output start, command finished + exit) | Shell integration | P1 |
| 9 ; msg / 99 / 777 | Desktop notifications | | P2 |
| 22 ; shape | Pointer shape | | P2 |
| 1337 ; … | iTerm2 proprietary (file transfer, marks, …) | Subset only | P2 |

OSC 52 is a security boundary: default to copy-only (like alacritty's `Osc52` policy), require configuration for clipboard reads, and cap payloads. OSC 8 links should be visually distinguishable and never opened automatically.

---

## 5. SGR

**P0:** `0` reset; `1` bold; `2` faint; `3` italic; `4` underline with `4:0`–`4:5` (none, single, double, curly, dotted, dashed); `5` blink; `7` reverse; `8` conceal; `9` strike; `21`/`22` normal intensity; `23` no italic; `24` no underline; `25` no blink; `27` no reverse; `28` reveal; `29` no strike; `30–37` fg; `38` extended fg; `39` default fg; `40–47` bg; `48` extended bg; `49` default bg; `53` overline; `55` no overline; `58` underline color; `59` default underline color; `90–97` bright fg; `100–107` bright bg.

**Extended colors:** `38;5;n`, `48;5;n`, `58;5;n` for the 256 palette; `38;2;r;g;b`, `48;2;r;g;b`, `58;2;r;g;b` for true color. Also accept the ITU T.416 colon forms `38:5:n` and `38:2::r:g:b` (and tolerate `38:2:r:g:b` without the empty color-space field).

**P2:** `6` rapid blink, `10–19` fonts, `50–52`/`54` frame/encircle, `60–65` ideogram attributes, `73–75` super/subscript. Treat `21` as double underline (xterm) and document the choice.

---

## 6. Input encoding

- **Legacy keys:** arrows `CSI A` (normal) vs `SS3 A` (DECCKM); `F1–F4` = `SS3 P/Q/R/S`; `F5+` = `CSI 15~` etc.; keypad `ESC O` codes; `Home`/`End` variants. Modifiers use `CSI 1 ; m A` with `m = 1 + shift(1) + alt(2) + ctrl(4)` and `CSI 27 ; m ; code ~` for modifyOtherKeys.
- **Kitty keyboard** (§3): encode key code as Unicode codepoint, with alternate keys and event type when requested.
- **Mouse:** X10 `CSI M Cb Cx Cy` (Cb+32, Cx+32, Cy+32, capped at 255 in legacy encodings); SGR `CSI < b ; x ; y M/m` with b bit 0–1 button, 2 release, 4 shift, 8 alt, 16 ctrl, 32 motion, 64 wheel; 1015 variant; 1016 pixel coordinates.
- **Bracketed paste:** wrap pasted text in `CSI 200 ~` / `CSI 201 ~`, do not interpret escapes inside it, and strip embedded `CSI 201 ~` to prevent injection.
- **Focus:** `CSI I` on focus in, `CSI O` on focus out when mode 1004 is set.

---

## 7. Unicode

### 7.1 Decoding
UTF-8 only for v1; reject overlongs, surrogates and out-of-range; replace malformed sequences with U+FFFD. Legacy charsets (`SO`/`SI` + G0–G3, DEC Special Graphics) are still needed for line-drawing (`ESC ( 0`) and are P0 for the G0 special graphics set.

### 7.2 Grapheme clustering
Use UAX #29 extended grapheme clusters (`unicode-segmentation`): combining marks, ZWJ emoji, regional-indicator pairs, Hangul, variation selectors, skin tones and Indic conjuncts (GB9c in recent Unicode). Store **one cluster per cell**, never split a cluster across cells.

### 7.3 Width policy
Compute width per cluster, in this order:

1. Control characters: 0 (execute, never draw).
2. Cluster consisting only of default-ignorable/combining code points: 0 if it attaches to a previous cell, otherwise render U+25CC dotted circle at width 1.
3. Regional-indicator pair (flag): 2; single indicator: 1.
4. Keycap sequence (`0-9#*` + VS16 + U+20E3): 2.
5. Emoji presentation sequence (base with `Emoji_Presentation=Yes`, or VS16): 2; VS15 forces text presentation width 1.
6. Well-formed emoji ZWJ sequence: 2 **for the whole cluster**.
7. East Asian `W`/`F`: 2.
8. East Asian `A` (ambiguous): 1 by default, 2 when `cjk_width` is enabled.
9. Everything else: 1.

`unicode-width` 0.2 already special-cases fully-qualified ZWJ sequences, emoji modifier sequences and emoji presentation sequences at string level; calling `cluster.width()` is a good base, but verify flags/keycaps/unqualified ZWJ sequences with tests. `wcwidth()` (Kuhn) is per-codepoint and outdated; do not use it directly.

### 7.4 Cell model
```rust
enum Cell {
    Grapheme { cluster: Grapheme, width: u8, attrs: Attrs, link: Option<LinkId> },
    Continuation, // right half of a wide cluster
}
```
Rules:

- A width-2 cluster occupies a leading cell + a continuation cell. Writing over **either** half clears both.
- Combining marks attach to the last cell that has a base grapheme, skipping continuations.
- Cursor movement and `BS` move by cells; landing on a continuation moves to its leading cell.
- Wide cluster at the last column: wrap first, then draw.
- Tabs go to the next tab stop (default every 8 columns, settable via HTS/TBC).
- `ED`/`EL` must not leave orphan continuations.
- Keep clusters inline (`SmallVec<[char; 2]>` or a compact string) to avoid one allocation per cell.

### 7.5 Emoji
VS15/VS16 presentation, skin-tone modifiers, ZWJ families, flags and keycaps must all be one cluster with stable width. Color emoji rendering is a Rune/font-fallback concern; the grid width must be independent of whether a glyph is found.

### 7.6 RTL / bidi
Terminals historically did not reorder (Kitty, Alacritty, WezTerm). That is changing: **kitty 1.0** supports opt-in bidi (ECMA-48 BDSM `CSI 8 h`, `CSI ? 2501 h`, SCP `CSI Ps ; Ps SP k`, using FriBidi), and WezTerm has experimental bidi (`wezterm-bidi`, `experimental_bidi`). Alacritty does not.

- **v1:** no bidi. Store and render logical order, keep selection/copy logical, document it.
- **Later:** implement mode-gated bidi per the terminal-wg bidi recommendation, with an explicit logical↔visual mapping for cursor, selection and mouse; test with kitty's `bidi.py`/`bidi_reorder.py` and Arabic/Hebrew corpora.

### 7.7 Reporting
Always cluster; answer `CSI ? 2027 $ p` with `CSI ? 2027 ; 1 $ y`. Do not normalize text (no NFC) and preserve variation selectors.

---

## 8. Colors
- 16 base colors, 256-entry palette, true color; per-cell fg/bg/underline color.
- Palette defaults should match xterm/Kitty for app compatibility; allow user overrides (OSC 4/104).
- Optional minimum-contrast correction (xterm/Kitty option) applied at render time, not in the grid.

---

## 9. Test suites

| Suite | What it covers | How to run | Caveats |
|---|---|---|---|
| **vttest** | VT100–VT420/xterm behavior: movement, screen features, charsets, double-size, keyboard, reports, insert/delete, reset | `git clone https://github.com/ThomasDickey/vttest-snapshots`, `./configure && make`, then `./vttest` **inside Cacharrito** | Interactive menu; automate with pexpect for CI. Menus 1–6, 8, 10 relevant; 7 (VT52) optional |
| **esctest** | Automated xterm-ideal escape-sequence tests (hundreds: cursor, erase, modes, margins, OSC, DCS…) | `git clone https://gitlab.freedesktop.org/terminal-wg/esctest`, run **inside Cacharrito**: `python2 esctest.py --expected-terminal=xterm --max-vt-level=4` | Python 2.7 shebang; needs a py2.7 runtime or a port. Tests xterm, not Kitty |
| **GNOME VTE tests** | Parser, modes, UTF-8, Unicode width, sixel, tab stops, pastify | `meson setup build && meson test -C build` (needs GTK build deps) | Unit tests, not end-to-end; useful as reference vectors |
| **kitty test suite** | Parser, screen, grapheme breaks, UTF-8 decode, mouse, keys, bidi, styles, clipboard | In the kitty source tree: `make test` (runs `python3 setup.py test`) | Best data-driven conformance source. `kitty_tests/*.json` (`parser_tests.json`, `screen_tests.json`, `GraphemeBreakTest.json`, `utf8_decode_tests.json`) can be reused by Cacharrito's own harness |
| **libvterm tests** | Parser, screen, wrapping, tabs, mouse, save/restore, UTF-8, reflow + vttest-derived cases | `make && make test` (Perl `t/run-test.pl` + `t/.libs/harness`) | Small, readable, easy to port cases |
| **alacritty ref tests** | Golden grid snapshots for CSI/ED/EL/scroll/alt-screen/hyperlinks/colors | `cargo test -p alacritty_terminal` (`tests/ref/*`) | Alacritty-specific model |
| **termwiz tests** | Parser, cell/surface, grapheme width | `cargo test -p termwiz` (plus `wezterm-cell`, `wezterm-surface`) | WezTerm-shaped |
| **terminal-wg** | Not a test suite: a specifications venue | `https://terminal-wg.pages.freedesktop.org` (e.g. the bidi recommendation) | Use as normative reference, not executable |
| **vtebench** | Throughput benchmark | `https://github.com/alacritty/vtebench` | Performance regression only |

Recommended CI matrix: Cacharrito's own golden tests generated from kitty/libvterm cases + `cargo test` for parser/width invariants; nightly/manual vttest + esctest in a PTY.

---

## 10. Crate coverage and gaps

Versions inspected: `vte` 0.15, `alacritty_terminal` 0.26.1-dev, `termwiz` from the current WezTerm tree.

| Crate | Provides | Gaps for Cacharrito |
|---|---|---|
| **`vte` 0.15** (parser + `ansi` Processor) | Williams state machine; UTF-8; C0/ESC/CSI/OSC/DCS dispatch; params/subparams; `Perform`/`Handler` traits; mode bookkeeping; synchronized-output timeout; Kitty keyboard mode stack; modifyOtherKeys; SGR/mode/color enums; hyperlink; charset mapping; RGB contrast helpers | No screen, grid or scrollback; no width/grapheme clustering; 7-bit only (no C1); no OSC semantics; no graphics; no bidi; no payload caps with `std` |
| **`alacritty_terminal` 0.26** | Full grid + scrollback + damage; selection/vi mode; 1049; mouse 1000/1002/1003/1005/1006; focus 1004; bracketed paste 2004; synchronized updates 2026; Kitty keyboard modes + modifyOtherKeys; OSC 0/1/2/4/8/10/11/12/52; true color; underline styles; wide/zero-width cells; DECCOLM, origin, charsets | 47/1047/1048 not handled (only 1049); no 1001/1015/1016/2027/2031; no OSC 7/22/133/1337/9/99/777; no DECRQSS/XTGETTCAP; no bidi; no graphics; grapheme model is base char + zero-width chars (no UAX #29 clusters); width per char via `unicode-width`; input encoding lives in the Alacritty GUI crate, not the library |
| **`termwiz`** (WezTerm) | Escape parser (`wezterm-escape-parser`); `Surface` line storage with grapheme clusters (`finl_unicode`); custom `WcWidth` tables (`wezterm-char-props`); Kitty keyboard flags; Kitty image protocol; OSC 133/1337 parsing; bidi plumbing (`wezterm-bidi`) | API is WezTerm-shaped and split across `termwiz`, `wezterm-cell`, `wezterm-surface`, `wezterm-escape-parser`; not a drop-in terminal core; adopting it means adopting WezTerm's model; Rune integration is ours regardless |

**Conclusion:** none of the three is a complete Kitty replacement. `vte` + a Cacharrito screen is the cleanest split; `alacritty_terminal` is the fastest path to a working grid but would need patches for alt-screen modes, graphemes and Kitty-specific OSC; `termwiz` has the best Unicode cell model but the least suitable API boundary.

---

## 11. Priority classification

### P0 — v1 (must to replace Kitty for daily terminal work)
- Parser state machine, UTF-8, C0/C1, CSI/OSC/DCS with caps and timeouts.
- Core CSI (§2), ANSI + DEC modes (§3), 47/1047/1048/1049, margins, origin, autowrap, tabs, DECSC/DECRC, DECSTR.
- SGR basics, 256 colors, true color, underline styles, underline color.
- Grapheme clustering, width policy, wide/continuation cells, combining marks, mode 2027 reporting.
- OSC 0/1/2, 4/104, 7, 8, 10/11/12/110/111/112, 52 (with policy).
- Mouse 1000/1002/1003/1006/1015, focus 1004, bracketed paste 2004, synchronized output 2026.
- Kitty keyboard flags 1/2/4 + modifyOtherKeys; DSR/DA/DECRQM replies; DECSCUSR.
- DEC Special Graphics, selection/copy/paste, scrollback, PTY and resize handling.

### P1 — v1.x (parity in practice)
- Kitty keyboard flags 8/16; 1007 alternate scroll; 1005 legacy mouse; 1016 pixel mouse.
- OSC 133 shell integration, notifications 9/99/777, pointer 22, a 1337 subset.
- DECRQSS, XTVERSION, XTGETTCAP; tabs/window ops (`CSI t`).
- 2031 color-scheme updates + DSR 996; minimum-contrast rendering.
- Reflow on resize; Kitty graphics protocol (needed by image-preview tools, not by shells/editors).

### P2 — later
- Bidi/RTL (BDSM, `CSI ? 2501`, SCP), sixel, iTerm2 images, OSC 66 text sizing, multiple cursors, DECCOLM/DECSCNM/VT52, XDG activation, glyph protocol, Windows ConPTY.

---

## 12. Risks

1. **Width/cluster bugs corrupt the grid.** One wrong width desynchronizes the cursor and every following cell. Mitigate with one width function, property tests (sum of cluster widths == cells reserved; no orphan continuations), `GraphemeBreakTest` and kitty's screen tests.
2. **Ambiguous semantics.** Wide char at the margin, pending wrap, erasing half a wide pair, 47 vs 1047 vs 1049 differ between terminals. Pick xterm behavior, document it, lock it with tests.
3. **C1 vs UTF-8 ambiguity.** Executing 0x9B as CSI inside UTF-8 input breaks text.
4. **OSC 52 / OSC 8 security.** Clipboard reads and hyperlink injection need policy, size caps and no auto-open.
5. **Memory/DoS.** Unterminated OSC/DCS, huge payloads, synchronized output that never ends: caps + timeout.
6. **Kitty keyboard vs IME/dead keys.** Test with Neovim, Helix, fish, tmux before declaring parity.
7. **Crate coupling.** `alacritty_terminal` and `vte` evolve with Alacritty; pin versions and vendor the test vectors.
8. **Bidi is a quagmire.** Kitty only added it in 1.0; do not promise it for v1, but keep line storage bidi-ready.
9. **Platform split.** Target is Arch/Wayland; the Windows host needs ConPTY only for development.

---

## 13. Sources

- xterm control sequences: https://invisible-island.net/xterm/ctlseqs/ctlseqs.html
- ECMA-48 (5th ed.): https://ecma-international.org/publications-and-standards/standards/ecma-48/
- DEC VT100/VT220/VT510 manuals and DEC STD 070: https://vt100.net/docs/
- Paul Williams' ANSI parser state machine: https://vt100.net/emu/dec_ansi_parser
- Unicode UAX #29 (graphemes): https://www.unicode.org/reports/tr29/
- Unicode UAX #11 (East Asian width): https://www.unicode.org/reports/tr11/
- Unicode UAX #9 (bidi): https://www.unicode.org/reports/tr9/
- Unicode UTS #51 (emoji): https://www.unicode.org/reports/tr51/
- Kitty keyboard protocol: https://sw.kovidgoyal.net/kitty/keyboard-protocol/
- Kitty protocol extensions: https://sw.kovidgoyal.net/kitty/protocol-extensions/
- Kitty graphics protocol: https://sw.kovidgoyal.net/kitty/graphics-protocol/
- terminal-wg bidi recommendation: https://terminal-wg.pages.freedesktop.org/bidi/recommendation/escape-sequences.html
- terminal-wg specifications: https://gitlab.freedesktop.org/terminal-wg/specifications
- wcwidth (Kuhn): https://www.cl.cam.ac.uk/~mgk25/ucs/wcwidth.c
- `unicode-width`: https://docs.rs/unicode-width
- `unicode-segmentation`: https://docs.rs/unicode-segmentation
- `vte` crate: https://docs.rs/vte
- `alacritty_terminal`: https://docs.rs/alacritty_terminal
- `termwiz`: https://docs.rs/termwiz
- vttest: https://invisible-island.net/vttest/
- esctest: https://gitlab.freedesktop.org/terminal-wg/esctest
- GNOME VTE: https://gitlab.gnome.org/GNOME/vte
- kitty: https://github.com/kovidgoyal/kitty
- libvterm: https://github.com/neovim/libvterm
- WezTerm: https://github.com/wezterm/wezterm