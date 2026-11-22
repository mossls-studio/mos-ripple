# mos_ripple — water ripples for EffectCraft

A raindrop hits the water: concentric waves spread from the drop point,
amplitude decays with distance, and a calm pool stays at the center. Highlights
and ring edges soften with an adjustable feather, and the whole effect fades out
by distance to the frame edges instead of being cut off.

A pixel effect: it rewrites the layer's pixels and never touches transform
properties.

| Field | Value |
| --- | --- |
| Effect ID | `mos.ripple` |
| Name | mos_ripple |
| Category | MOS Deform |
| Version | 1.1.0 |
| Author | MOSSLS |
| Plug-in ABI | 1 (`ec_api_version` = 1) |
| Manifest schema | 2 (parameter groups) |
| Render parameters | 20 f64 (16 UI parameters; point/color are expanded) |
| Platform | EffectCraft desktop, effectcraft-cli |

## Install

The package is a single `mos_ripple.wasm` with no dependencies.

1. **Install (recommended)**: Effect ▸ Install Effect Plug-in… and pick
   `dist\zh-zh\mos_ripple.wasm` (or `dist\en-en\...` for an English UI).
   The file is copied into `%APPDATA%\EffectCraft\Plug-ins` and loaded on every start.
2. **Load once**: Effect ▸ Load Effect Plug-in… — only for the current session.
3. **CLI**:
   `effectcraft-cli script --eval "app.run('effect.plugins.load', {path: '…\\mos_ripple.wasm'})"`

Uninstall = delete `Plug-ins\mos_ripple.wasm`. A new version does not overwrite an
old file with the same name; remove the old one first.

`dist` contains four language packs:

```
dist/zh-zh/mos_ripple.wasm   Chinese names + Chinese parameters (default)
dist/zh-en/mos_ripple.wasm   Chinese names + English parameters
dist/en-zh/mos_ripple.wasm   English names + Chinese parameters
dist/en-en/mos_ripple.wasm   English names + English parameters
dist/mos_ripple/             legacy alias (= zh-zh)
```

## Parameters

16 UI parameters; `Center` expands to x / y and `Tint` to r / g / b / a, so
`ec_render` receives 20 f64 values.

| # | Parameter | id | Type | Default | Range | Group | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Refraction | `amount` | slider | 100 % | 0–300 | Shape | Total displacement; higher = stronger relief |
| 2 | Ring spacing | `scale` | slider | 100 % | 5–400 | Shape | Distance between crests; higher = sparser rings |
| 3 | Flow speed | `speed` | slider | 55 % | 0–300 | Shape | Phase speed; 0 = completely still |
| 4 | Influence | `size` | slider | 55 % | 2–100 | Shape | Amplitude decay scale; lower = ripples die sooner |
| 5 | Center | `anchor` | point | (0.5, 0.5) | 0–1 | Shape | Drop point, also the phase origin |
| 6 | Feather | `feather` | slider | 40 % | 0–100 | Shape | Height-field blur radius + highlight width |
| 7 | Edge fade | `edge_fade` | slider | 50 % | 0–100 | Shape | Width of the frame-edge fade band; 0 = no fade |
| 8 | Dispersion | `dispersion` | slider | 15 % | 0–100 | Surface | R / B refraction difference |
| 9 | Highlight | `highlight` | slider | 80 % | 0–300 | Surface | Wet sheen + soft glints |
| 10 | Rim light | `rim` | slider | 60 % | 0–300 | Surface | Grazing-angle Fresnel, biased to the lit side |
| 11 | Light angle | `light_angle` | angle | 135° | 0–360 | Surface | 0° = right, 90° = up (screen space) |
| 12 | Tint | `tint` | color | pale blue | — | Surface | Tints transmitted light only |
| 13 | Tint amount | `tint_amount` | slider | 0 % | 0–100 | Surface | Tint mix |
| 14 | Sampling | `sampling` | popup | Bilinear | 3 | Output | Bilinear / Bicubic / Nearest |
| 15 | Edges | `edge_mode` | popup | Stretch | 4 | Output | Stretch / Repeat / Mirror / Transparent |
| 16 | Mix | `mix` | slider | 100 % | 0–100 | Output | Blend with the original |

When refraction, tint, highlight and rim are all 0, the effect returns the source
untouched.

## Usage notes

- **Whole frame**: put the effect on an **adjustment layer** so everything below
  is composited first. On a single layer it can only move that layer's own pixels
  and large offsets get clipped at the layer bounds.
- **Drop point**: drag `Center` onto the subject or a bright area. Ripples read
  best over highlights; over a pure dark area only the rim light shows the rings.
- **Ring spacing**: `Ring spacing` 100 % is about 54 px per crest at 960×540;
  40–70 is tight rain, 120–200 is a slow, large water surface. Below 15 % the
  half-resolution grid approaches Nyquist and dense rings start to alias.
- **Influence**: `Influence` 55 % covers roughly 0.275 × the short side in radius;
  beyond that the amplitude falls as `1/(1+q⁴)`. Use 90–100 for “the whole pool”.
- **Feather**: 0 = cut ring edges and needle highlights; 40–60 is natural water;
  80–100 approaches a matte/frosted surface. There is no separate frost
  parameter — high feather plus reduced highlight approximates it.
- **Edge fade**: default 50 % gives an ~81 px fade band at 960×540. Set it to 0
  when the effect should run all the way to the frame edge (or with
  `Edges = Transparent`).
- **Highlight / rim**: 100 / 60 is wet water. For diamond sparkle raise highlight
  to 140–200 and drop feather to 20–30; for a matte look drop highlight to 40–70.
- **Dispersion** 10–25 % looks natural; above 45 % is a stylized prism.
- **Transparent edges**: `Edges = Transparent` suits a ripple on a transparent
  layer; very large refraction can sample outside the frame and leave a
  transparent gap — keep `Refraction` below 180 in that setup.
- **Multiple drops**: one instance has one center. Duplicate the effect instance
  and change `Center`, or apply it to different layers.

## Algorithm

**1. Radial height field.** With radius `r` from the drop point and `q = r / decay`:

```
lambda = max(4, min_dim * scale% * 0.10)      // ring spacing (frame pixels)
decay  = max(lambda, size% * min_dim * 0.5)    // amplitude decay scale
env    = 1 / (1 + q⁴)
v      = 0.62 · env · (1 − 0.16 q) · calm(r) · sin(k r − ω t)
```

`k = 2π / lambda`, `ω = 4.2 · speed%`. `calm(r)` is the central calm pool: the
inner `0.55 × 0.75λ` is exactly 0, then a `smoothstep` ramp reaches `0.75λ`.
This keeps the first crest far enough from the origin that there is no dark
target or needle highlight at the exact center.

The height field is generated at **half resolution** (`inv_g = 0.5`): a radial
wave is a low-frequency surface, so half resolution saves 4× the trigonometry and
is bilinearly interpolated back.

**2. Feather.** After the height field is built, one `blur1_inplace` pass applies
a single-channel box blur with radius `feather% × 0.02 × short-side grid pixels`
(about 0–5 grid pixels at 960×540; four directional passes with a continuous
radius). Ring edges and normals soften together, so the sharp highlight is no
longer pasted onto the ring like a knife cut. This is the only height-field blur;
there is no per-pixel repeated blur.

**3. Gradient → normal.** After feathering, the height field is backed up for crest detection and then replaced in place by `∂h/∂x`, with `∂h/∂y` stored separately. At render time the gradient is read bilinearly: displacement `d = (gx, gy) · inv_g · 1.15λ · amount%`, normal `n = normalize(−gx·k, −gy·k, 1)` with `k = (λ / π) × 0.72` normalized by wavelength so the peak slope stays near `0.72` across ring spacings and resolutions.

**4. Dispersion.** R uses `1 − ca` times the displacement, B uses `1 + ca`, and
G is the midpoint of the two samples. Only two samples instead of three: the
midpoint error is invisible in 8-bit output at sane dispersion values. When
dispersion is on, the two chromatic samples stay bilinear; only the main sample
follows the `Sampling` option.

**5. Lighting.** Uses a flat-water-referenced (`ndh − hz`) single-lobe Blinn half-vector gated by the local analytic wave phase `sin φ`, placing soft highlights on the lit flank of wave crests while smoothly fading out in troughs and flat water:

- `u²` (broad wet sheen) plus `u² ~ u⁶` blended by `Feather`: softens and widens with feather, landing on the lit side of wave crests instead of splitting into hard double edge lines;
- directional rim light: `smoothstep(|∇| · 1.25)² × crest × (0.15 + 0.85 u)`, attenuated with feather so back-facing edges never get a hard outline;
- subtle back-slope shading (up to 10%) for crisp volumetric relief.

**6. Edge fade.** Each pixel takes its minimum distance to the four frame edges:

```
fade = smoothstep(dist / (edge_fade% × 0.30 × min_dim))
```

`fade` multiplies displacement, tint, highlight and rim, so the effect disappears
continuously at the frame border. With `edge_fade = 0` the fade is skipped.

**7. Output.** In premultiplied alpha, RGB is clamped to `[0, a]`, then blended
with the original by `mix`.

## Performance

The host runs plug-ins in a **wasmi interpreter**; the same kernel is roughly an
order of magnitude faster under Node/V8. Measured on this machine with V8
(Node 22.22.2, Windows 11), single frame of `ec_render`, excluding compositing
and PNG encoding (numbers vary with CPU state):

| Resolution | Default | Dense | Wide | Strong feather | Edge fade 0 | Bicubic | No light |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 960×540 | 78 ms | 73 ms | 71 ms | 79 ms | 86 ms | 74 ms | 44 ms |
| 1920×1080 | 353 ms | 362 ms | 359 ms | 409 ms | 428 ms | 344 ms | 237 ms |

Dispersion 0 saves one sample; `Highlight / Rim` both 0 skips the lighting block
(about 40 % faster); `Edge fade = 0` skips one smoothstep per pixel and barely
matters. Feather itself is only a half-resolution single-channel blur, far
cheaper than a full-resolution image blur.

**Preview advice.** A full-resolution 1080p frame through the interpreter is not
real-time. Dropping playback resolution to **50 %** (1/4 of the pixels) is the
single most effective lever; next is turning off dispersion, setting highlight /
rim to 0, or setting `Edge fade` to 0.

## Layout

```
src/lib.rs            Rust no_std kernel (ABI 1)
src/kit.rs            shared kernel: arena, std-free math, sampling, blur, gradients (frozen)
src/manifest.json     parameters and metadata (injected into the wasm data section at build time)
src/i18n.json         four-language overlay
build.js              localize manifest → cargo build → assemble dist
tools/test_wasm.js    fake-host self-test: ABI, checks, 11 samples, per-frame timing
tools/engine_check.jsx  real-engine smoke test: load → apply → 3 shots
tests/assets/         real footage (photo-960x540.rgba, git-ignored)
dist/                 installable artifacts
```

## Development

```powershell
node build.js                 # build all four language variants
node build.js --variant=zh-zh # build one variant
node tools\test_wasm.js       # 960×540 samples + timing → tests\out
node tools\test_wasm.js --wasm=dist\en-en\mos_ripple.wasm
node tools\test_wasm.js --w=1920 --h=1080
```

Real-footage comparison: convert an image to rgba8 at
`tests/assets/photo-960x540.rgba`, then run `node tools/test_wasm.js --card=photo`;
output goes to `tests/out/photo/`.

```bash
ffmpeg -i in.png -vf "scale=960:540:force_original_aspect_ratio=increase,crop=960:540" \
  -pix_fmt rgba -f rawvideo tests/assets/photo-960x540.rgba
```

The self-test runs 7 checks: API version, manifest id = `mos.ripple`, `mix=0`
returning the source byte-for-byte, two renders with identical parameters being
identical, the default parameters changing enough pixels, the feather parameter
actually changing the frame, and all-zero effect values returning the source.
The loader also rejects any wasm import.

Compile check (does not write dist; confirms no_std and no warnings):

```bash
MOS_MANIFEST_FILE=$PWD/build/manifest.zh-zh.json \
  cargo build --release --target wasm32-unknown-unknown --target-dir build/target
```

Real-engine smoke test (needs the EffectCraft CLI; not run automatically here):

```bash
effectcraft-cli script tools/engine_check.jsx
```

Output goes to `tests/out/engine/`.

## Known limitations

- Refraction is a gradient approximation of a 2D height field; there is no real
  ray tracing, total internal reflection or environment reflection. The sense of
  water comes from displacement, dispersion and highlights.
- One instance has one drop point, so the rings are mathematically perfect
  concentric circles; real raindrops interfere with each other. Use several
  effect instances with different `Center` values for multiple drops.
- The height field is half resolution: below `Ring spacing` 15 % dense rings
  approach the grid Nyquist limit and start to alias; at normal spacing it is
  not noticeable.
- There is no separate frost parameter. `Feather` 80–100 plus reduced highlight
  only approximates a matte surface; it does not blur the background image.
- Edge fade is a screen-space fixed-width band (`edge_fade% × 0.30 × short side`);
  with extreme aspect ratios or a very small `Influence` the band can feel wide
  relative to the effect.
- `Edges = Transparent` with a large displacement can sample outside the frame
  and produce a transparent gap at the edge.
- Lighting is additive; on an almost pure-white background the highlight still
  sits near 1.0, it just no longer produces the old hard white lines.
- Per-pixel cost is high; 1080p real-time preview is not practical — see the
  preview advice above.

---

## License

AGPL-3.0-or-later (GNU Affero General Public License, version 3 or later). See
`LICENSE` in the repository root.
