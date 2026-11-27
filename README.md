<p align="center"><img src="app/web/icons/icon-192.png" width="96" alt="TopoCraft"></p>

<h1 align="center">TopoCraft</h1>

<p align="center"><b>Sculpt, retopologize, unwrap, bake and paint 3D models.</b><br>
In the browser, on Windows and on Android tablets. Made for fingers, pens and mice.</p>

<p align="center"><img src="docs/assets/texture.jpg" width="860" alt="TopoCraft"></p>

- **Try it:** [future-past-creatives.github.io/TopoCraft](https://future-past-creatives.github.io/TopoCraft/) — no install, works offline after the first visit.
- **Download:** Windows, Android and web builds on the [v0.1.0 release](https://github.com/Future-Past-Creatives/TopoCraft/releases/tag/v0.1.0).

---

## What it does

TopoCraft takes a model from a sculpt to a textured, game-ready asset. Five tabs share one scene:

| Tab | What you do there |
|---|---|
| **Sculpt** | Shape and colour the high-poly model: Draw, Clay, Inflate, Smooth, Grab, Flatten, Pinch, Crease, Layer, Snake Hook, Nudge, Twist, Mask, vertex Paint, Select. Mirror and radial symmetry, pen pressure, lazy mouse, falloff shapes, dynamic detail. Remesh, decimate, subdivide, repair, new base shapes, polygon editing (extrude, inset, merge, dissolve, fill, bridge, flip). |
| **Retopo** | Build the low-poly: Pencil strips (join open borders), Tube for limbs, Build, Extend, Insert Loop (with preview), Knife, Fill Hole, Move, Relax brush, Select, Delete. Auto Retopo makes an all-quad mesh in one click. Poles are highlighted. |
| **Unwrap** | Mark seams by hand or by angle, unwrap into islands (from your seams or automatic charts), pack, relax, and check the stretch heatmap. |
| **Bake** | Normal (tangent, OpenGL/DirectX), world normal, colour, ambient occlusion, height, position and curvature, multi-threaded on desktop. See the result lit (PBR) in real time. |
| **Texture** | Paint PBR channels (colour, roughness, metal, height) on the model across UV seams. Paint and fill layers, blend modes, painted masks, smart masks (worn edges, cavities, occlusion, top dust, bottom dirt, noise), smart materials, image fills projected from three sides, mirror painting. |

The app opens with a sample bat: a textured FBX that went through the whole pipeline (vertex colours from its texture, auto retopo, unwrap, bake, and the baked colour as a hand-painted layer).

### Files

- **Open:** FBX (binary, with embedded textures), OBJ, STL, `.topocraft` projects. Drag and drop works too.
- **Save:** `.topocraft` project (everything: sculpt, retopo mesh, UVs, seams, bakes, layers).
- **Export:** OBJ (sculpt or retopo mesh) with baked or painted PNG maps (base colour, roughness, metallic, AO, ORM, normal, height), STL for printing.
- **Autosave** (desktop): every few minutes after changes; *Recover autosave* in the menu.

### Controls

| | Mouse / keyboard | Touch |
|---|---|---|
| Orbit | right-drag | one finger on empty space |
| Pan | middle-drag, Shift + right-drag | two fingers |
| Zoom | wheel | pinch |
| Undo / redo | Ctrl+Z / Ctrl+Y | two- / three-finger tap |
| Tabs | 1 – 5 | top bar |
| Tools | letter keys (shown in tooltips) | left dock |
| Brush size | `[` `]`, Size slider | Size slider |
| Smooth while sculpting | hold Shift | Smooth tool |
| Invert a brush | hold Ctrl | Subtract option |
| Mirror | X | top-right toggle |
| Frame model / views | F · Shift+8 front, Shift+9 side, Shift+7 top | View menu |

Touch mode (☰ menu) makes every control bigger; it turns on by itself on touch screens.

---

## Build from source

**Windows, quickest:** double-click `run.bat` and pick *Desktop app*, *Web app* or *Build release packages* (or run `run.bat desktop`, `run.bat web`, `run.bat build`). It needs Rust for the desktop app, Python for the local web app, and Git Bash for building packages.

Requirements: [Rust](https://rustup.rs) (stable), and for the web build `rustup target add wasm32-unknown-unknown` and [wasm-pack](https://rustwasm.github.io/wasm-pack/).

```bash
cd app
cargo run --release                 # desktop app
cargo test --release                # unit tests
wasm-pack build --target web --release --no-typescript --no-pack --out-dir web/pkg --out-name topocraft
python -m http.server --directory web 8000   # then open http://localhost:8000
```

Everything at once (tests, Windows zip, web zip, GitHub Pages copy in `docs/app`, Android APK):

```bash
ANDROID_HOME=/path/to/Android/Sdk KEYSTORE=release.jks KEYPASS=... ./release.sh
```

The Android app (`android/`) wraps the web build in a full-screen WebView and is built with the plain SDK tools (build-tools, a platform, a JDK) — no Gradle or NDK. Without `KEYSTORE` the APK step is skipped.

### Useful command-line switches

| | |
|---|---|
| `--stage sculpt\|retopo\|unwrap\|bake\|texture` | open on a tab |
| `--screenshot out.png` | save a screenshot and quit |
| `--make-demo model.fbx out.topocraft [faces] [texture]` | run the whole pipeline on a model and save a project (this makes `app/assets/bat.topocraft`) |
| `TOPOCRAFT_SCRIPT="tool=Draw; drag=0.4,0.5,0.6,0.5; call=bake"` | scripted input for checks (`stage=`, `tool=`, `drag=`, `cdrag=`, `sdrag=`, `click=`, `wait=`, `clear`, `prim=`, `call=`) |

### Code map

| File | |
|---|---|
| `app/src/app.rs` | the app: stages, tools, viewport input, drawing, files |
| `app/src/app/chrome.rs` | the interface: floating panels, dock, sliders, inspector |
| `app/src/icons.rs` | vector icon set |
| `app/src/render.rs` | GPU renderer (wgpu): meshes, PBR shader, screen-space lines |
| `app/src/geom.rs` | mesh, math, picking grid |
| `app/src/sculpt.rs` | brushes, dynamic detail, voxel remesh, base shapes |
| `app/src/decimate.rs` | quadric decimation, quad pairing, auto retopo |
| `app/src/edit_ops.rs` | polygon editing, knife, fill hole |
| `app/src/uvbake.rs` | seams, unwrap (Tutte + ARAP), packing, baking |
| `app/src/paint.rs` | texture painting: layers, masks, smart materials |
| `app/src/fbx.rs`, `obj.rs`, `stl.rs`, `project.rs` | file formats |
| `app/src/demo.rs` | the one-shot pipeline used for the startup project |
| `docs/` | GitHub Pages site: homepage + the web app in `docs/app` |
| `android/` | Android wrapper and build script |

### GitHub Pages

Settings → Pages → *Deploy from a branch* → `main`, folder `/docs`. The homepage is `docs/index.html`; **Try it** opens `docs/app/`. Run `release.sh` (or copy `app/web` into `docs/app`) after changing the app.

---

## Roadmap

Multires levels, booleans, several objects per scene, edge slide, contour retopo, coloured quad strips, LSCM unwrapping, island rotation in packing, GPU baking, editable cage, layer folders, stencils and projection painting, blur/smudge tools, emissive and opacity channels, glTF export, reference images, pie menus, light theme, orthographic views, undo history.
