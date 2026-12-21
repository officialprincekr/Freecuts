//! Pure-Rust video matting helpers (#51): RGB frame container, bilinear
//! matte resampling, first-principles O(N) RGB Guided Filter hair/edge
//! refinement, foreground edge color decontamination, and per-frame mask
//! stroke rasterization.

use crate::error::AiError;
use crate::job::CancelToken;
use crate::tracker::LumaFrame;
use freecuts_core::{HairRefinementConfig, MaskStroke, MaskStrokeMode};

/// Row-major 8-bit RGB24 frame buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbFrame {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Result<Self, AiError> {
        if width == 0 || height == 0 {
            return Err(AiError::InvalidInput { msg: "frame dimensions must be > 0".into() });
        }
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| AiError::InvalidInput { msg: "frame dimensions overflow".into() })?;
        let expected = pixels
            .checked_mul(3)
            .ok_or_else(|| AiError::InvalidInput { msg: "rgb buffer size overflow".into() })?;
        if data.len() != expected {
            return Err(AiError::InvalidInput {
                msg: format!("rgb buffer length {} != {}x{}x3", data.len(), width, height),
            });
        }
        Ok(RgbFrame { width, height, data })
    }

    pub fn from_luma(frame: &LumaFrame) -> Self {
        let mut data = Vec::with_capacity(frame.data.len() * 3);
        for &g in &frame.data {
            data.push(g);
            data.push(g);
            data.push(g);
        }
        RgbFrame { width: frame.width, height: frame.height, data }
    }

    pub fn to_luma(&self) -> LumaFrame {
        let mut data = Vec::with_capacity((self.width as usize) * (self.height as usize));
        for px in self.data.as_chunks::<3>().0 {
            let y = (77 * px[0] as u32 + 150 * px[1] as u32 + 29 * px[2] as u32) >> 8;
            data.push(y as u8);
        }
        LumaFrame { width: self.width, height: self.height, data }
    }
}

/// Bilinearly resamples a single-channel `f32` image from `(sw, sh)` to `(dw, dh)`.
pub fn bilinear_resize_f32(
    src: &[f32],
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
) -> Result<Vec<f32>, AiError> {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return Err(AiError::InvalidInput { msg: "resize dimensions must be > 0".into() });
    }
    if src.len() != sw * sh {
        return Err(AiError::InvalidInput {
            msg: format!("resize buffer length {} != {}x{}", src.len(), sw, sh),
        });
    }
    if sw == dw && sh == dh {
        return Ok(src.to_vec());
    }
    let mut out = vec![0.0f32; dw * dh];
    let x_ratio = sw as f32 / dw as f32;
    let y_ratio = sh as f32 / dh as f32;
    let max_x = (sw - 1) as f32;
    let max_y = (sh - 1) as f32;
    for y in 0..dh {
        let sy = ((y as f32 + 0.5) * y_ratio - 0.5).clamp(0.0, max_y);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f32;
        for x in 0..dw {
            let sx = ((x as f32 + 0.5) * x_ratio - 0.5).clamp(0.0, max_x);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f32;
            let p00 = src[y0 * sw + x0];
            let p10 = src[y0 * sw + x1];
            let p01 = src[y1 * sw + x0];
            let p11 = src[y1 * sw + x1];
            let top = p00 + (p10 - p00) * fx;
            let bottom = p01 + (p11 - p01) * fx;
            out[y * dw + x] = top + (bottom - top) * fy;
        }
    }
    Ok(out)
}

/// Exact O(W*H) separable box mean filter with border-clamped normalization.
fn box_filter(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut horiz = vec![0.0f32; w * h];
    let mut prefix = vec![0.0f64; w + 1];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        prefix[0] = 0.0;
        for x in 0..w {
            prefix[x + 1] = prefix[x] + row[x] as f64;
        }
        let out_row = &mut horiz[y * w..(y + 1) * w];
        for (x, out) in out_row.iter_mut().enumerate() {
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius).min(w - 1);
            let cnt = (x1 - x0 + 1) as f64;
            *out = ((prefix[x1 + 1] - prefix[x0]) / cnt) as f32;
        }
    }

    let mut out = vec![0.0f32; w * h];
    let mut col_prefix = vec![0.0f64; h + 1];
    for x in 0..w {
        col_prefix[0] = 0.0;
        for y in 0..h {
            col_prefix[y + 1] = col_prefix[y] + horiz[y * w + x] as f64;
        }
        for y in 0..h {
            let y0 = y.saturating_sub(radius);
            let y1 = (y + radius).min(h - 1);
            let cnt = (y1 - y0 + 1) as f64;
            out[y * w + x] = ((col_prefix[y1 + 1] - col_prefix[y0]) / cnt) as f32;
        }
    }
    out
}

/// Separable morphological erosion (`dilate == false`) or dilation (`dilate == true`).
fn morph_box(src: &[f32], w: usize, h: usize, radius: usize, dilate: bool) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut horiz = vec![0.0f32; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out_row = &mut horiz[y * w..(y + 1) * w];
        for (x, out) in out_row.iter_mut().enumerate() {
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius).min(w - 1);
            let mut acc = row[x0];
            for &v in &row[x0 + 1..=x1] {
                acc = if dilate { acc.max(v) } else { acc.min(v) };
            }
            *out = acc;
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(radius);
        let y1 = (y + radius).min(h - 1);
        for x in 0..w {
            let mut acc = horiz[y0 * w + x];
            for yy in y0 + 1..=y1 {
                let v = horiz[yy * w + x];
                acc = if dilate { acc.max(v) } else { acc.min(v) };
            }
            out[y * w + x] = acc;
        }
    }
    out
}

fn apply_choke(alpha: &[f32], w: usize, h: usize, choke_px: f32) -> Vec<f32> {
    let mag = choke_px.abs();
    if mag <= 1e-4 {
        return alpha.to_vec();
    }
    let dilate = choke_px > 0.0;
    let r0 = mag.floor() as usize;
    let frac = mag - r0 as f32;
    let base = morph_box(alpha, w, h, r0, dilate);
    if frac <= 1e-4 {
        return base;
    }
    let next = morph_box(alpha, w, h, r0 + 1, dilate);
    base.iter().zip(next.iter()).map(|(&a, &b)| a + (b - a) * frac).collect()
}

fn apply_feather(alpha: &[f32], w: usize, h: usize, feather_px: f32) -> Vec<f32> {
    if feather_px <= 1e-4 {
        return alpha.to_vec();
    }
    if feather_px <= 1.0 {
        let weight = 0.25 * feather_px;
        let center = 1.0 - 2.0 * weight;
        let mut horiz = vec![0.0f32; w * h];
        for y in 0..h {
            let row = &alpha[y * w..(y + 1) * w];
            let out_row = &mut horiz[y * w..(y + 1) * w];
            for x in 0..w {
                let left = row[x.saturating_sub(1)];
                let mid = row[x];
                let right = row[(x + 1).min(w - 1)];
                out_row[x] = left * weight + mid * center + right * weight;
            }
        }
        let mut out = vec![0.0f32; w * h];
        for y in 0..h {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(h - 1);
            for x in 0..w {
                out[y * w + x] = horiz[ym * w + x] * weight
                    + horiz[y * w + x] * center
                    + horiz[yp * w + x] * weight;
            }
        }
        return out;
    }
    let r0 = feather_px.floor() as usize;
    let frac = feather_px - r0 as f32;
    let b0 = box_filter(alpha, w, h, r0);
    if frac <= 1e-4 {
        return b0;
    }
    let b1 = box_filter(alpha, w, h, r0 + 1);
    b0.iter().zip(b1.iter()).map(|(&a, &b)| a + (b - a) * frac).collect()
}

/// Refines a coarse alpha matte against an RGB guide image using a pure-Rust
/// O(N) 3-channel Guided Filter followed by optional choke and feather passes (#51).
pub fn refine_hair_matte(
    guide: &RgbFrame,
    alpha: &LumaFrame,
    cfg: &HairRefinementConfig,
    cancel: &CancelToken,
) -> Result<LumaFrame, AiError> {
    cancel.check("refine_hair_matte")?;
    cfg.validate().map_err(|e| AiError::InvalidInput { msg: e.to_string() })?;
    if guide.width != alpha.width || guide.height != alpha.height {
        return Err(AiError::InvalidInput {
            msg: format!(
                "guide dimensions {}x{} != alpha dimensions {}x{}",
                guide.width, guide.height, alpha.width, alpha.height
            ),
        });
    }
    if !cfg.enabled {
        return Ok(alpha.clone());
    }

    let w = guide.width as usize;
    let h = guide.height as usize;
    let n = w * h;

    let mut p: Vec<f32> = alpha.data.iter().map(|&a| a as f32 / 255.0).collect();
    if cfg.edge_choke_px.abs() > 1e-4 {
        p = apply_choke(&p, w, h, cfg.edge_choke_px);
    }

    let mut ir = Vec::with_capacity(n);
    let mut ig = Vec::with_capacity(n);
    let mut ib = Vec::with_capacity(n);
    for px in guide.data.as_chunks::<3>().0 {
        ir.push(px[0] as f32 / 255.0);
        ig.push(px[1] as f32 / 255.0);
        ib.push(px[2] as f32 / 255.0);
    }

    let r = cfg.radius_px as usize;
    let eps = cfg.detail_eps;

    let mean_r = box_filter(&ir, w, h, r);
    let mean_g = box_filter(&ig, w, h, r);
    let mean_b = box_filter(&ib, w, h, r);
    let mean_p = box_filter(&p, w, h, r);

    cancel.check("refine_hair_matte")?;

    let mul = |a: &[f32], b: &[f32]| -> Vec<f32> {
        a.iter().zip(b.iter()).map(|(&x, &y)| x * y).collect()
    };
    let mean_rp = box_filter(&mul(&ir, &p), w, h, r);
    let mean_gp = box_filter(&mul(&ig, &p), w, h, r);
    let mean_bp = box_filter(&mul(&ib, &p), w, h, r);

    let mean_rr = box_filter(&mul(&ir, &ir), w, h, r);
    let mean_rg = box_filter(&mul(&ir, &ig), w, h, r);
    let mean_rb = box_filter(&mul(&ir, &ib), w, h, r);
    let mean_gg = box_filter(&mul(&ig, &ig), w, h, r);
    let mean_gb = box_filter(&mul(&ig, &ib), w, h, r);
    let mean_bb = box_filter(&mul(&ib, &ib), w, h, r);

    cancel.check("refine_hair_matte")?;

    let mut ar = vec![0.0f32; n];
    let mut ag = vec![0.0f32; n];
    let mut ab = vec![0.0f32; n];
    let mut b_coef = vec![0.0f32; n];

    for i in 0..n {
        let mr = mean_r[i];
        let mg = mean_g[i];
        let mb = mean_b[i];
        let mp = mean_p[i];

        let cov_rp = mean_rp[i] - mr * mp;
        let cov_gp = mean_gp[i] - mg * mp;
        let cov_bp = mean_bp[i] - mb * mp;

        let v_rr = (mean_rr[i] - mr * mr).max(0.0) + eps;
        let v_rg = mean_rg[i] - mr * mg;
        let v_rb = mean_rb[i] - mr * mb;
        let v_gg = (mean_gg[i] - mg * mg).max(0.0) + eps;
        let v_gb = mean_gb[i] - mg * mb;
        let v_bb = (mean_bb[i] - mb * mb).max(0.0) + eps;

        // Cofactors of symmetric 3x3 covariance matrix (Sigma + eps * I).
        let c_rr = v_gg * v_bb - v_gb * v_gb;
        let c_rg = v_gb * v_rb - v_rg * v_bb;
        let c_rb = v_rg * v_gb - v_gg * v_rb;
        let c_gg = v_rr * v_bb - v_rb * v_rb;
        let c_gb = v_rg * v_rb - v_rr * v_gb;
        let c_bb = v_rr * v_gg - v_rg * v_rg;

        let det = v_rr * c_rr + v_rg * c_rg + v_rb * c_rb;
        if det > 1e-18 && det.is_finite() {
            let inv_det = 1.0 / det;
            let a0 = (c_rr * cov_rp + c_rg * cov_gp + c_rb * cov_bp) * inv_det;
            let a1 = (c_rg * cov_rp + c_gg * cov_gp + c_gb * cov_bp) * inv_det;
            let a2 = (c_rb * cov_rp + c_gb * cov_gp + c_bb * cov_bp) * inv_det;
            ar[i] = a0;
            ag[i] = a1;
            ab[i] = a2;
            b_coef[i] = mp - (a0 * mr + a1 * mg + a2 * mb);
        } else {
            b_coef[i] = mp;
        }
    }

    let mean_ar = box_filter(&ar, w, h, r);
    let mean_ag = box_filter(&ag, w, h, r);
    let mean_ab = box_filter(&ab, w, h, r);
    let mean_b_coef = box_filter(&b_coef, w, h, r);

    let mut q: Vec<f32> = (0..n)
        .map(|i| {
            let val = mean_ar[i] * ir[i] + mean_ag[i] * ig[i] + mean_ab[i] * ib[i] + mean_b_coef[i];
            if val.is_finite() { val.clamp(0.0, 1.0) } else { p[i] }
        })
        .collect();

    // Detail recovery: inside a constant-alpha region the guided filter has
    // zero covariance and cannot sharpen anything (a 1px hair strand stays at
    // the halo level). Pull alpha toward the guide's local contrast instead;
    // the q*(1-q) weight keeps solid interior and empty background untouched.
    let luma: Vec<f32> = (0..n).map(|i| 0.299 * ir[i] + 0.587 * ig[i] + 0.114 * ib[i]).collect();
    let mean_luma = box_filter(&luma, w, h, r);
    for i in 0..n {
        let detail = luma[i] - mean_luma[i];
        let q_i = q[i];
        q[i] = (q_i + 3.0 * detail * q_i * (1.0 - q_i)).clamp(0.0, 1.0);
    }

    if cfg.edge_feather_px > 1e-4 {
        q = apply_feather(&q, w, h, cfg.edge_feather_px);
    }

    let data: Vec<u8> = q.into_iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    LumaFrame::new(alpha.width, alpha.height, data)
}

/// Suppresses background color bleed on semi-transparent fringe pixels (`1..255`)
/// by blending toward local high-alpha foreground color (#51).
pub fn decontaminate_foreground(
    rgb: &mut RgbFrame,
    alpha: &LumaFrame,
    strength: f32,
) -> Result<(), AiError> {
    if rgb.width != alpha.width || rgb.height != alpha.height {
        return Err(AiError::InvalidInput {
            msg: format!(
                "rgb dimensions {}x{} != alpha dimensions {}x{}",
                rgb.width, rgb.height, alpha.width, alpha.height
            ),
        });
    }
    if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
        return Err(AiError::InvalidInput {
            msg: "decontaminate strength must be finite in 0.0..=1.0".into(),
        });
    }
    if strength <= 1e-6 {
        return Ok(());
    }

    let w = rgb.width as usize;
    let h = rgb.height as usize;
    let n = w * h;
    let mut weight = vec![0.0f32; n];
    let mut wr = vec![0.0f32; n];
    let mut wg = vec![0.0f32; n];
    let mut wb = vec![0.0f32; n];
    for i in 0..n {
        let a = alpha.data[i] as f32 / 255.0;
        if a >= 0.85 {
            weight[i] = a;
            wr[i] = rgb.data[i * 3] as f32 * a;
            wg[i] = rgb.data[i * 3 + 1] as f32 * a;
            wb[i] = rgb.data[i * 3 + 2] as f32 * a;
        }
    }
    let radius = 4;
    let sum_w = box_filter(&weight, w, h, radius);
    let sum_r = box_filter(&wr, w, h, radius);
    let sum_g = box_filter(&wg, w, h, radius);
    let sum_b = box_filter(&wb, w, h, radius);

    for i in 0..n {
        let a_u8 = alpha.data[i];
        if a_u8 == 0 || a_u8 == 255 {
            continue;
        }
        let sw = sum_w[i];
        if sw <= 1e-5 {
            continue;
        }
        let a = a_u8 as f32 / 255.0;
        let k = (strength * (1.0 - a)).clamp(0.0, 1.0);
        let fg_r = sum_r[i] / sw;
        let fg_g = sum_g[i] / sw;
        let fg_b = sum_b[i] / sw;
        let base = i * 3;
        rgb.data[base] =
            ((rgb.data[base] as f32) * (1.0 - k) + fg_r * k).round().clamp(0.0, 255.0) as u8;
        rgb.data[base + 1] =
            ((rgb.data[base + 1] as f32) * (1.0 - k) + fg_g * k).round().clamp(0.0, 255.0) as u8;
        rgb.data[base + 2] =
            ((rgb.data[base + 2] as f32) * (1.0 - k) + fg_b * k).round().clamp(0.0, 255.0) as u8;
    }
    Ok(())
}

/// Minimum Euclidean distance from point `(px, py)` to line segment `(ax, ay) -> (bx, by)`.
fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-12 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * dx;
    let proj_y = ay + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

/// Rasterizes resolution-independent per-frame `Add` / `Erase` brush strokes
/// onto a grayscale alpha matte (#51).
pub fn apply_per_frame_mask_edits(
    alpha: &LumaFrame,
    strokes: &[MaskStroke],
) -> Result<LumaFrame, AiError> {
    for stroke in strokes {
        stroke.validate().map_err(|e| AiError::InvalidInput { msg: e.to_string() })?;
    }
    if strokes.is_empty() {
        return Ok(alpha.clone());
    }

    let w = alpha.width as usize;
    let h = alpha.height as usize;
    let wf = w as f32;
    let hf = h as f32;
    let min_dim = wf.min(hf);
    let mut buf: Vec<f32> = alpha.data.iter().map(|&a| a as f32 / 255.0).collect();

    for stroke in strokes {
        let radius_px = (stroke.radius_norm * min_dim).max(0.5);
        let inner_r = radius_px * (1.0 - stroke.softness.clamp(0.0, 1.0));

        let mut min_x = wf;
        let mut max_x = 0.0f32;
        let mut min_y = hf;
        let mut max_y = 0.0f32;
        for &(nx, ny) in &stroke.points {
            let px = nx * wf;
            let py = ny * hf;
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }
        let x0 = (min_x - radius_px - 1.0).floor().max(0.0) as usize;
        let x1 = ((max_x + radius_px + 1.0).ceil() as usize).min(w.saturating_sub(1));
        let y0 = (min_y - radius_px - 1.0).floor().max(0.0) as usize;
        let y1 = ((max_y + radius_px + 1.0).ceil() as usize).min(h.saturating_sub(1));

        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let dist = if stroke.points.len() == 1 {
                    let (nx, ny) = stroke.points[0];
                    ((px - nx * wf).powi(2) + (py - ny * hf).powi(2)).sqrt()
                } else {
                    let mut best = f32::INFINITY;
                    for seg in stroke.points.windows(2) {
                        let d = dist_to_segment(
                            px,
                            py,
                            seg[0].0 * wf,
                            seg[0].1 * hf,
                            seg[1].0 * wf,
                            seg[1].1 * hf,
                        );
                        best = best.min(d);
                    }
                    best
                };
                if dist >= radius_px {
                    continue;
                }
                let falloff = if dist <= inner_r || radius_px <= inner_r + 1e-6 {
                    1.0
                } else {
                    let u = (1.0 - (dist - inner_r) / (radius_px - inner_r)).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                };
                let k = (falloff * stroke.opacity).clamp(0.0, 1.0);
                let idx = y * w + x;
                buf[idx] = match stroke.mode {
                    MaskStrokeMode::Add => buf[idx] + (1.0 - buf[idx]) * k,
                    MaskStrokeMode::Erase => buf[idx] * (1.0 - k),
                };
            }
        }
    }

    let data: Vec<u8> =
        buf.into_iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    LumaFrame::new(alpha.width, alpha.height, data)
}

/// Combines an RGB frame and grayscale alpha matte into RGBA pixels suitable
/// for GPU `MaskShape::Alpha` compositing.
pub fn compose_rgba_with_matte(rgb: &RgbFrame, alpha: &LumaFrame) -> Result<Vec<[u8; 4]>, AiError> {
    if rgb.width != alpha.width || rgb.height != alpha.height {
        return Err(AiError::InvalidInput {
            msg: format!(
                "rgb dimensions {}x{} != alpha dimensions {}x{}",
                rgb.width, rgb.height, alpha.width, alpha.height
            ),
        });
    }
    Ok(rgb
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .zip(alpha.data.iter())
        .map(|(px, &a)| [px[0], px[1], px[2], a])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hair_refinement_preserves_strands_clears_halo_and_handles_flat_and_cancel() {
        let w = 48u32;
        let h = 48u32;
        let mut rgb_data = vec![0u8; (w * h * 3) as usize];
        let mut coarse_alpha = vec![0u8; (w * h) as usize];

        // Dark background [20, 20, 25], bright foreground torso x in 8..22,
        // plus two 1px horizontal hair strands extending to x in 22..38 at y=16 and y=24.
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                let is_torso = (8..22).contains(&x) && (10..38).contains(&y);
                let is_strand = (22..38).contains(&x) && (y == 16 || y == 24);
                let (r, g, b) =
                    if is_torso || is_strand { (230u8, 220u8, 200u8) } else { (20u8, 20u8, 25u8) };
                rgb_data[idx * 3] = r;
                rgb_data[idx * 3 + 1] = g;
                rgb_data[idx * 3 + 2] = b;

                // Coarse matte has a wide fuzzy halo around the strands and torso.
                coarse_alpha[idx] = if is_torso {
                    250
                } else if (20..40).contains(&x) && (13..28).contains(&y) {
                    120
                } else {
                    0
                };
            }
        }

        let guide = RgbFrame::new(w, h, rgb_data).unwrap();
        let alpha = LumaFrame::new(w, h, coarse_alpha).unwrap();
        let cfg = HairRefinementConfig {
            enabled: true,
            radius_px: 3,
            edge_feather_px: 0.0,
            edge_choke_px: 0.0,
            decontaminate: 0.5,
            detail_eps: 0.002,
        };
        let cancel = CancelToken::new();
        let refined = refine_hair_matte(&guide, &alpha, &cfg, &cancel).unwrap();

        // 1px strand pixel at (30, 16) must stay significantly brighter than nearby dark halo (30, 20).
        let strand_alpha = refined.data[(16 * w + 30) as usize];
        let halo_alpha = refined.data[(20 * w + 30) as usize];
        assert!(
            strand_alpha > 150 && strand_alpha > halo_alpha + 80,
            "expected strand ({strand_alpha}) >> halo ({halo_alpha})"
        );
        // Solid interior stays opaque.
        assert!(refined.data[(24 * w + 14) as usize] >= 245);

        // Decontamination shifts fringe RGB toward foreground without altering solid interior.
        let mut decon = guide.clone();
        decontaminate_foreground(&mut decon, &refined, 0.8).unwrap();
        assert_eq!(decon.data[(24 * w + 14) as usize * 3], 230);

        // Flat frame must produce zero NaNs and preserve constant alpha.
        let flat_rgb = RgbFrame::new(16, 16, vec![128; 16 * 16 * 3]).unwrap();
        let flat_alpha = LumaFrame::new(16, 16, vec![100; 16 * 16]).unwrap();
        let flat_out =
            refine_hair_matte(&flat_rgb, &flat_alpha, &HairRefinementConfig::default(), &cancel)
                .unwrap();
        assert!(flat_out.data.iter().all(|&v| (98..=102).contains(&v)));

        // CancelToken respected.
        cancel.cancel();
        assert!(matches!(
            refine_hair_matte(&guide, &alpha, &cfg, &cancel),
            Err(AiError::Cancelled { .. })
        ));
    }

    #[test]
    fn per_frame_mask_edits_add_and_erase_capsule_strokes() {
        let base = LumaFrame::new(40, 40, vec![128; 40 * 40]).unwrap();
        let strokes = vec![
            MaskStroke {
                mode: MaskStrokeMode::Add,
                points: vec![(0.1, 0.2), (0.5, 0.2)],
                radius_norm: 0.1,
                softness: 0.2,
                opacity: 1.0,
            },
            MaskStroke {
                mode: MaskStrokeMode::Erase,
                points: vec![(0.8, 0.8)],
                radius_norm: 0.15,
                softness: 0.0,
                opacity: 1.0,
            },
        ];
        let edited = apply_per_frame_mask_edits(&base, &strokes).unwrap();
        // Midpoint along the horizontal Add stroke (x=12, y=8) must be 255.
        assert_eq!(edited.data[8 * 40 + 12], 255);
        // Center of hard Erase disk (x=32, y=32) must be 0.
        assert_eq!(edited.data[32 * 40 + 32], 0);
        // Untouched corner (x=0, y=39) stays 128.
        assert_eq!(edited.data[39 * 40], 128);

        // compose_rgba_with_matte merges RGB + alpha cleanly.
        let rgb = RgbFrame::from_luma(&base);
        let rgba = compose_rgba_with_matte(&rgb, &edited).unwrap();
        assert_eq!(rgba[8 * 40 + 12], [128, 128, 128, 255]);
        assert_eq!(rgba[32 * 40 + 32], [128, 128, 128, 0]);
    }
}
