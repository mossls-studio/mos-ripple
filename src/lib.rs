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

/// 径向环形波，返回 (折射基准尺度, 法线增益)。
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
) -> (f32, f32) {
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
    // 环边和法线一起变软，锐利高光不会像刀刻一样贴在环上。
    let radius = clamp01(feather * 0.01) * 0.02 * min_grid;
    blur1_inplace(hb, gw, gh, radius, pre);

    (lambda_full * 1.15, min_grid * 0.105)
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
    let gbuf = arena_alloc(gn * 4) as *mut f32;
    let src = arena_alloc(n * 16) as *mut f32;
    let long = if w > h { w } else { h };
    let pre = arena_alloc((long + 1) * 16) as *mut f32;
    if hbuf.is_null() || gbuf.is_null() || src.is_null() || pre.is_null() {
        return 1;
    }

    unsafe {
        // ---- 1. 备份原图
        let mut i = 0;
        while i < n4 {
            *src.add(i) = *px.add(i);
            i += 1;
        }

        // ---- 2. 高度场（含单通道羽化）→ 梯度场
        let (base_disp, normal_gain) = build_height(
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
        make_gradients(hbuf, gbuf, gw, gh);

        // ---- 3. 位移与光照参数
        let amt = amount * 0.01;
        let disp_k = inv_g * base_disp * amt;
        let dmax = 0.55 * min_dim;
        let ca = dispersion * 0.10;
        let la = light_angle * PI / 180.0;
        let lx = fcos(la);
        let ly = -fsin(la); // 屏幕 y 向下，0° = 右、90° = 上
        let lz = 0.75;
        let inv_hl = inv_sqrt(lx * lx + ly * ly + (lz + 1.0) * (lz + 1.0));
        let hx = lx * inv_hl;
        let hy = ly * inv_hl;
        let hz = (lz + 1.0) * inv_hl;
        let two_phase = ca > 0.005;
        // 色散两条边只差几个像素，用双线性就够；双三次留给主采样。
        let chroma_method = if sampling == 1 { 0 } else { sampling };

        // 羽化在着色里的第二个作用：把锐利高光摊宽、菲涅耳收敛。
        // 高光指数在 ^32（针尖）和 ^12（宽柔）之间按羽化插值。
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

                // 高光 + 边缘光（涟漪没有独立的边缘环）。
                if (highlight > 0.0 || rim > 0.0) && fade > 0.0 {
                    let nx = -gx * normal_gain;
                    let ny = -gy * normal_gain;
                    let n2 = nx * nx + ny * ny;
                    let invn = inv_sqrt(n2 + 1.0);
                    let ndh = (nx * hx + ny * hy + hz) * invn;
                    let dir = clamp01(ndh);
                    // Blinn 高光拆成两瓣：
                    //   ^8  宽而淡的湿润光泽，给水面一点整体潮气；
                    //   ^12 ~ ^32 柔和碎光，羽化越大越宽，不再是针尖白线。
                    let d2 = dir * dir;
                    let d4 = d2 * d2;
                    let p8 = d4 * d4;
                    let p12 = p8 * d4;
                    let p16 = p8 * p8;
                    let p32 = p16 * p16;
                    let tight = p32 + (p12 - p32) * feather_n;
                    let spec = (p8 * 0.11 + tight * 0.55 * (1.0 - 0.25 * feather_n)) * highlight;
                    // Schlick 菲涅耳：只有接近掠射的陡坡才反光，迎光侧更亮。
                    let g1 = 1.0 - invn;
                    let g2 = g1 * g1;
                    let g4 = g2 * g2;
                    let fres = g4 * g1 * rim * (0.6 + 1.4 * dir) * fres_k;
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
