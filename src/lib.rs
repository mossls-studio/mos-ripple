// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 MOSSLS
//
// mos_ripple —— 水面涟漪：雨点砸中的水面，同心波从落点向外扩散。
// 高度场是径向正弦波，振幅随距离衰减，正中心留一块平静水面；
// 高度场做一次单通道羽化，再在着色里加宽高光、收敛菲涅耳，
// 最后按到画面四边的距离淡出，边缘不会出现一刀切。

#![no_std]

mod kit;

use core::panic::PanicInfo;
use kit::*;

static MANIFEST: &[u8] = include_bytes!(env!("MOS_MANIFEST_FILE"));

#[panic_handler]
fn on_panic(_: &PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[no_mangle]
pub extern "C" fn ec_api_version() -> i32 {
    1
}

#[no_mangle]
pub extern "C" fn ec_manifest_ptr() -> i32 {
    MANIFEST.as_ptr() as i32
}

#[no_mangle]
pub extern "C" fn ec_manifest_len() -> i32 {
    MANIFEST.len() as i32
}

#[no_mangle]
pub extern "C" fn ec_alloc(n: i32) -> i32 {
    arena_reset(n.max(16) as usize)
}

// ---------------------------------------------------------------- 高度场

/// 单通道双线性采样（读半分辨率高度值 `hval` 用）。
#[inline]
unsafe fn sample1_at(buf: *const f32, w: i32, h: i32, fx: f32, fy: f32) -> f32 {
    let x = clampf(fx, 0.0, (w - 1) as f32);
    let y = clampf(fy, 0.0, (h - 1) as f32);
    let x0f = floorf(x);
    let y0f = floorf(y);
    let x0 = x0f as usize;
    let y0 = y0f as usize;
    let x1 = if x0 + 1 < w as usize { x0 + 1 } else { x0 };
    let y1 = if y0 + 1 < h as usize { y0 + 1 } else { y0 };
    let tx = x - x0f;
    let ty = y - y0f;
    let wi = w as usize;
    let o00 = y0 * wi + x0;
    let o01 = y0 * wi + x1;
    let o10 = y1 * wi + x0;
    let o11 = y1 * wi + x1;
    let w00 = (1.0 - tx) * (1.0 - ty);
    let w01 = tx * (1.0 - ty);
    let w10 = (1.0 - tx) * ty;
    let w11 = tx * ty;
    *buf.add(o00) * w00 + *buf.add(o01) * w01 + *buf.add(o10) * w10 + *buf.add(o11) * w11
}

/// 径向环形波，返回 (折射基准尺度, 法线增益, 波数 k)。
///
/// `min_full` 是画面短边（画面像素），`inv_g` 是「网格像素 / 画面像素」。
/// 波长与衰减都在画面像素里算，再乘 `inv_g` 落到半分辨率网格上，
/// 这样改网格密度不会改变环距和影响范围。
#[allow(clippy::too_many_arguments)]
unsafe fn build_height(
    hb: *mut f32,
    gw: usize,
    gh: usize,
    scale: f32,
    size: f32,
    speed: f32,
    time: f32,
    ax: f32,
    ay: f32,
    feather: f32,
    min_full: f32,
    inv_g: f32,
    pre: *mut f32,
) -> (f32, f32, f32) {
    let min_grid = minf(gw as f32, gh as f32);
    let sc = scale * 0.01;
    let sz = size * 0.01;

    let lambda_full = maxf(4.0, min_full * sc * 0.10);
    let lambda = maxf(2.0, lambda_full * inv_g);
    let decay_full = maxf(lambda_full, sz * min_full * 0.5);
    let decay = maxf(2.0, decay_full * inv_g);

    let k = TAU / lambda;
    let omega = 4.2 * speed * 0.01;
    let phase0 = -time * omega;
    let inv_decay = 1.0 / decay;
    // 正中心留一块真正的平静水面：内圈 55% 完全平（v = 0），
    // 再用 smoothstep 平滑过渡到 0.75λ。否则第一个波峰离圆心太近，
    // 会在中心压出一圈暗靶心 + 一个针尖高光。
    let calm = lambda * 0.75;
    let calm_flat = calm * 0.55;
    let inv_calm_ramp = 1.0 / (calm - calm_flat);

    let mut y = 0;
    while y < gh {
        let dy = (y as f32 + 0.5) - ay;
        let row = y * gw;
        let mut x = 0;
        while x < gw {
            let dx = (x as f32 + 0.5) - ax;
            let r = sqrtf(dx * dx + dy * dy);
            let q = r * inv_decay;
            let q2 = q * q;
            // 1/(1+q⁴)：中心振幅饱满，外圈迅速衰减。
            let env = 1.0 / (1.0 + q2 * q2);
            let edge = maxf(0.0, 1.0 - q * 0.16);
            let cf = clamp01((r - calm_flat) * inv_calm_ramp);
            let fade = smoothstep01(cf);
            let v = 0.50 * env * edge * fade * fsin(k * r + phase0);
            *hb.add(row + x) = v;
            x += 1;
        }
        y += 1;
    }

    // 羽化：只对高度场做一次单通道盒式模糊（四趟，半径连续变化）。
    // 环边和法线一起变软，并按波长约束上限以免密环被过度抹平。
    let f_n = clamp01(feather * 0.01);
    let radius = minf(f_n * 0.02 * min_grid, lambda * 0.22 * f_n);
    blur1_inplace(hb, gw, gh, radius, pre);

    // 法线增益按波长归一化：最大坡度始终约 0.72，落在波峰侧面而不是拆成双硬线。
    (lambda_full * 1.15, (lambda / PI) * 0.72, k)
}

// ---------------------------------------------------------------- 渲染

#[no_mangle]
pub extern "C" fn ec_render(
    pixels: i32,
    width: i32,
    height: i32,
    params: i32,
    nparams: i32,
    time: f64,
    _scale: f64,
) -> i32 {
    if width <= 0 || height <= 0 || pixels == 0 || params == 0 {
        return 0;
    }
    if nparams < 20 {
        return 1;
    }
    let w = width as usize;
    let h = height as usize;
    let n = w * h;
    if n == 0 || n > 16_000_000 {
        return 1;
    }
    let wf = w as f32;
    let hf = h as f32;
    let min_dim = minf(wf, hf);

    let px = pixels as *mut f32;
    let prm = params as *const f64;
    let p = |i: usize| -> f32 {
        let v = unsafe { *prm.add(i) };
        if v.is_finite() {
            v as f32
        } else {
            0.0
        }
    };

    let amount = clampf(p(0), 0.0, 300.0);
    let scale = clampf(p(1), 5.0, 400.0);
    let speed = clampf(p(2), 0.0, 300.0);
    let size = clampf(p(3), 2.0, 100.0);
    let ax = clampf(p(4), 0.0, wf - 1.0);
    let ay = clampf(p(5), 0.0, hf - 1.0);
    let feather = clampf(p(6), 0.0, 100.0);
    let edge_fade = clampf(p(7), 0.0, 100.0);
    let dispersion = clamp01(p(8) * 0.01);
    let highlight = clampf(p(9), 0.0, 300.0) * 0.01;
    let rim = clampf(p(10), 0.0, 300.0) * 0.01;
    let light_angle = p(11);
    let tint_r = clamp01(p(12));
    let tint_g = clamp01(p(13));
    let tint_b = clamp01(p(14));
    let tint_amount = clamp01(p(16) * 0.01);
    let sampling = p(17) as i32;
    let edge = p(18) as i32;
    let mix = clamp01(p(19) * 0.01);

    let t = if time.is_finite() { time as f32 } else { 0.0 };

    if mix <= 0.0 || (amount <= 0.0 && tint_amount <= 0.0 && highlight <= 0.0 && rim <= 0.0) {
        return 0;
    }

    let wi = w as i32;
    let hi = h as i32;
    let n4 = n * 4;

    // 环形波是低频曲面，半分辨率足够；羽化也在这个网格上做。
    let inv_g = 0.5;
    let gw = maxf(2.0, floorf(wf * inv_g)) as usize;
    let gh = maxf(2.0, floorf(hf * inv_g)) as usize;
    let gn = gw * gh;

    let hbuf = arena_alloc(gn * 4) as *mut f32;
    let hval = arena_alloc(gn * 4) as *mut f32;
    let gbuf = arena_alloc(gn * 4) as *mut f32;
    let src = arena_alloc(n * 16) as *mut f32;
    let long = if w > h { w } else { h };
    let pre = arena_alloc((long + 1) * 16) as *mut f32;
    if hbuf.is_null() || hval.is_null() || gbuf.is_null() || src.is_null() || pre.is_null() {
        return 1;
    }

    unsafe {
        // ---- 1. 备份原图
        let mut i = 0;
        while i < n4 {
            *src.add(i) = *px.add(i);
            i += 1;
        }

        // ---- 2. 高度场（含单通道羽化）→ 备份高度供波峰判别 → 梯度场
        let (base_disp, normal_gain, k) = build_height(
            hbuf,
            gw,
            gh,
            scale,
            size,
            speed,
            t,
            ax * inv_g,
            ay * inv_g,
            feather,
            min_dim,
            inv_g,
            pre,
        );
        let mut gi = 0;
        while gi < gn {
            *hval.add(gi) = *hbuf.add(gi);
            gi += 1;
        }
        make_gradients(hbuf, gbuf, gw, gh);

        // ---- 3. 位移与光照参数
        let amt = amount * 0.01;
        let disp_k = inv_g * base_disp * amt;
        let dmax = 0.55 * min_dim;
        let ca = dispersion * 0.10;
        let la = light_angle * PI / 180.0;
        let lx = fcos(la);
        let ly = -fsin(la); // 屏幕 y 向下，0° = 右、90° = 上
        let lz = 0.50;
        let inv_ll = inv_sqrt(lx * lx + ly * ly + lz * lz);
        let lnx = lx * inv_ll;
        let lny = ly * inv_ll;
        let lnz = lz * inv_ll;
        let inv_hl = inv_sqrt(lnx * lnx + lny * lny + (lnz + 1.0) * (lnz + 1.0));
        let hx = lnx * inv_hl;
        let hy = lny * inv_hl;
        let hz = (lnz + 1.0) * inv_hl;
        let inv_one_minus_hz = 1.0 / (1.0 - hz);
        let two_phase = ca > 0.005;
        // 色散两条边只差几个像素，用双线性就够；双三次留给主采样。
        let chroma_method = if sampling == 1 { 0 } else { sampling };

        // 羽化在着色里的第二个作用：把高光摊宽、菲涅耳收敛。
        let feather_n = clamp01(feather * 0.01);
        let fres_k = 1.0 - 0.55 * feather_n;

        // 边缘淡出：到画面四边的最小距离做 smoothstep。
        let mut fade_denom = 0.0;
        let has_fade = edge_fade > 0.01;
        if has_fade {
            fade_denom = 1.0 / (edge_fade * 0.01 * 0.30 * min_dim);
        }

        let gwi = gw as i32;
        let ghi = gh as i32;
        let gx_base = hbuf as *const f32;
        let gy_base = gbuf as *const f32;
        let hv_base = hval as *const f32;

        let mut y = 0;
        while y < h {
            let row = y * w;
            let gy_pos = y as f32 * inv_g;
            // 到上下边的距离只和 y 有关，循环外先算好。
            let dy_edge = minf(y as f32, (h - 1 - y) as f32);
            let mut x = 0;
            while x < w {
                let i = row + x;
                let (gx, gy) = grad_at(gx_base, gy_base, gwi, ghi, x as f32 * inv_g, gy_pos);
                let o = i * 4;
                let orr = *px.add(o);
                let org = *px.add(o + 1);
                let orb = *px.add(o + 2);
                let ora = *px.add(o + 3);

                let mut fade = 1.0;
                if has_fade {
                    let dx_edge = minf(x as f32, (w - 1 - x) as f32);
                    let dist = minf(dx_edge, dy_edge);
                    fade = smoothstep01(dist * fade_denom);
                }

                // 位移和所有高光都乘 fade：效果在画面边缘自然消失。
                let mut dx = gx * disp_k * fade;
                let mut dy = gy * disp_k * fade;
                if dx > dmax {
                    dx = dmax;
                } else if dx < -dmax {
                    dx = -dmax;
                }
                if dy > dmax {
                    dy = dmax;
                } else if dy < -dmax {
                    dy = -dmax;
                }

                let fxg = x as f32 + dx;
                let fyg = y as f32 + dy;

                // 色散：R 偏折少一点，B 多一点，G 取两次采样中点。
                let (mut r, mut g, mut b, mut a);
                if two_phase {
                    let sr = sample(
                        src,
                        wi,
                        hi,
                        edge,
                        chroma_method,
                        x as f32 + dx * (1.0 - ca),
                        y as f32 + dy * (1.0 - ca),
                    );
                    let sb = sample(
                        src,
                        wi,
                        hi,
                        edge,
                        chroma_method,
                        x as f32 + dx * (1.0 + ca),
                        y as f32 + dy * (1.0 + ca),
                    );
                    r = sr.r;
                    g = (sr.g + sb.g) * 0.5;
                    b = sb.b;
                    a = (sr.a + sb.a) * 0.5;
                } else {
                    let s = sample(src, wi, hi, edge, sampling, fxg, fyg);
                    r = s.r;
                    g = s.g;
                    b = s.b;
                    a = s.a;
                }

                // 染色：只染透射光，不染后面的高光；同样跟随边缘淡出。
                let tk = tint_amount * fade;
                if tk > 0.0 {
                    r *= 1.0 - tk + tint_r * tk;
                    g *= 1.0 - tk + tint_g * tk;
                    b *= 1.0 - tk + tint_b * tk;
                }

                // 高光 + 边缘光：高光落在波峰迎光侧面，波谷与平水面不亮、不描硬边。
                if (highlight > 0.0 || rim > 0.0) && fade > 0.0 {
                    let nx = -gx * normal_gain;
                    let ny = -gy * normal_gain;
                    let n2 = nx * nx + ny * ny;
                    if n2 > 1.0e-7 {
                        let n_mag = sqrtf(n2);
                        let hv = sample1_at(hv_base, gwi, ghi, x as f32 * inv_g, gy_pos);
                        let g_norm = sqrtf(gx * gx + gy * gy) / k;
                        let amp_local = sqrtf(hv * hv + g_norm * g_norm);
                        let sin_phi = hv / (amp_local + 1.0e-5);
                        let crest = smoothstep01((sin_phi + 0.15) * 0.95);
                        let wave_gate = smoothstep01(n_mag * 2.8);

                        let invn = inv_sqrt(n2 + 1.0);
                        let ndh = (nx * hx + ny * hy + hz) * invn;
                        let u = clamp01((ndh - hz) * inv_one_minus_hz);
                        let u2 = u * u;
                        let u4 = u2 * u2;
                        let u6 = u4 * u2;
                        let tight = u6 + (u2 - u6) * feather_n;
                        let spec = (u2 * 0.24 + tight * 0.56 * (1.0 - 0.22 * feather_n))
                            * crest
                            * wave_gate
                            * highlight;

                        let graz = smoothstep01(n_mag * 1.25);
                        let fres = (graz * graz) * crest * (0.15 + 0.85 * u) * 0.30 * rim * fres_k;

                        let back_face = clamp01(-(nx * lnx + ny * lny) * 1.1);
                        let back_shade = back_face
                            * (1.0 - crest * 0.6)
                            * wave_gate
                            * fade
                            * minf(0.10, highlight * 0.07 + rim * 0.03);
                        r *= 1.0 - back_shade;
                        g *= 1.0 - back_shade;
                        b *= 1.0 - back_shade;

                        // 亮背景上收一点高光，别把白窗烧成一团光。
                        let lum = clamp01(r * 0.299 + g * 0.587 + b * 0.114);
                        let atten = 1.0 - 0.55 * lum;
                        let lr = spec * 0.98 + fres * 0.72;
                        let lg = spec * 0.99 + fres * 0.86;
                        let lb = spec * 1.00 + fres * 1.00;
                        r += lr * a * fade * atten;
                        g += lg * a * fade * atten;
                        b += lb * a * fade * atten;
                    }
                }

                if mix < 1.0 {
                    r = orr + (r - orr) * mix;
                    g = org + (g - org) * mix;
                    b = orb + (b - orb) * mix;
                    a = ora + (a - ora) * mix;
                }

                if a >= 0.0 {
                    r = clampf(r, 0.0, a);
                    g = clampf(g, 0.0, a);
                    b = clampf(b, 0.0, a);
                } else {
                    r = maxf(0.0, r);
                    g = maxf(0.0, g);
                    b = maxf(0.0, b);
                    a = 0.0;
                }

                *px.add(o) = r;
                *px.add(o + 1) = g;
                *px.add(o + 2) = b;
                *px.add(o + 3) = a;

                x += 1;
            }
            y += 1;
        }
    }

    0
}

// ---------------------------------------------------------------- 画面叠加层 (Viewer Overlay)

struct BufWriter {
    ptr: *mut u8,
    cap: usize,
    len: usize,
}

impl BufWriter {
    fn push_bytes(&mut self, s: &[u8]) {
        if self.len + s.len() > self.cap {
            return;
        }
        let mut i = 0;
        while i < s.len() {
            unsafe {
                *self.ptr.add(self.len + i) = s[i];
            }
            i += 1;
        }
        self.len += s.len();
    }

    fn push_str(&mut self, s: &str) {
        self.push_bytes(s.as_bytes());
    }

    fn push_u32(&mut self, mut n: u32) {
        if n == 0 {
            self.push_bytes(b"0");
            return;
        }
        let mut buf = [0u8; 12];
        let mut i = 12;
        while n > 0 {
            i -= 1;
            buf[i] = b'0' + (n % 10) as u8;
            n /= 10;
        }
        self.push_bytes(&buf[i..]);
    }

    fn push_f32(&mut self, mut v: f32) {
        if !v.is_finite() {
            self.push_bytes(b"0.0");
            return;
        }
        if v < 0.0 {
            self.push_bytes(b"-");
            v = -v;
        }
        let scaled = (v * 10.0 + 0.5).min(9_999_999.0) as u32;
        self.push_u32(scaled / 10);
        self.push_bytes(b".");
        self.push_u32(scaled % 10);
    }

    fn push_pt(&mut self, x: f32, y: f32) {
        self.push_bytes(b"[");
        self.push_f32(x);
        self.push_bytes(b",");
        self.push_f32(y);
        self.push_bytes(b"]");
    }
}

#[no_mangle]
pub extern "C" fn ec_overlay(
    params: i32,
    nparams: i32,
    _time: f64,
    lw: f64,
    lh: f64,
    out: i32,
    cap: i32,
) -> i32 {
    if params == 0 || out == 0 || nparams < 12 || cap < 512 {
        return 0;
    }
    let prm = params as *const f64;
    let p = |i: usize| -> f32 {
        let v = unsafe { *prm.add(i) };
        if v.is_finite() {
            v as f32
        } else {
            0.0
        }
    };
    let scale = clampf(p(1), 5.0, 400.0);
    let size = clampf(p(3), 2.0, 100.0);
    let ax = p(4);
    let ay = p(5);
    let light_angle = p(11);
    let min_full = minf(maxf(1.0, lw as f32), maxf(1.0, lh as f32));
    let lambda_full = maxf(4.0, min_full * (scale * 0.01) * 0.10);
    let calm_r = maxf(6.0, lambda_full * 0.75);
    let outer_r = maxf(calm_r + 8.0, (size * 0.01) * min_full * 0.5);
    let la = light_angle * PI / 180.0;
    let ldx = fcos(la);
    let ldy = -fsin(la);
    let arrow_len = minf(outer_r * 0.85, maxf(32.0, min_full * 0.12));

    let mut w = BufWriter {
        ptr: out as *mut u8,
        cap: cap as usize,
        len: 0,
    };
    w.push_str("[{\"kind\":\"circle\",\"center\":");
    w.push_pt(ax, ay);
    w.push_str(",\"radius\":");
    w.push_f32(calm_r);
    w.push_str(",\"color\":[0.25,0.82,1.0,0.85],\"width\":1.5},{\"kind\":\"circle\",\"center\":");
    w.push_pt(ax, ay);
    w.push_str(",\"radius\":");
    w.push_f32(outer_r);
    w.push_str(",\"color\":[0.25,0.82,1.0,0.88],\"width\":1.6,\"dashed\":true},{\"kind\":\"arrow\",\"from\":");
    w.push_pt(ax, ay);
    w.push_str(",\"to\":");
    w.push_pt(ax + ldx * arrow_len, ay + ldy * arrow_len);
    w.push_str(",\"color\":[1.0,0.78,0.22,0.92],\"width\":1.75}]");
    w.len as i32
}
