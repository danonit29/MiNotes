use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::ink::StrokePoint;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickShapeKind {
    None,
    Line,
    Circle,
    Ellipse,
    Triangle,
    Rectangle,
    Polygon,
    Star,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pt2 {
    pub x: f64,
    pub y: f64,
}

impl Pt2 {
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn dist(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CircleFit {
    pub center: Pt2,
    pub radius: f64,
    pub residual: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EllipseFit {
    pub center: Pt2,
    pub semi_major: f64,
    pub semi_minor: f64,
    pub angle_rad: f64,
    pub residual: f64,
}

#[derive(Clone, Debug, Default)]
pub struct PolygonFit {
    pub vertices: Vec<Pt2>,
    pub residual: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StarFit {
    pub center: Pt2,
    pub outer_radius: f64,
    pub inner_radius: f64,
    pub rotation_rad: f64,
    pub crossed: bool,
    pub residual: f64,
}

#[derive(Clone, Debug)]
pub struct ClassifyResult {
    pub kind: QuickShapeKind,
    pub confidence: f64,
    pub points: Vec<Pt2>,
}

fn centroid(pts: &[Pt2]) -> Pt2 {
    let n = pts.len().max(1) as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |acc, p| (acc.0 + p.x, acc.1 + p.y));
    Pt2::new(sx / n, sy / n)
}

fn point_to_segment_distance(p: Pt2, a: Pt2, b: Pt2) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-24 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    p.dist(Pt2::new(a.x + t * dx, a.y + t * dy))
}

fn mean_distance_to_segments(pts: &[Pt2], verts: &[Pt2], closed: bool) -> f64 {
    if verts.len() < 2 || pts.is_empty() {
        return f64::MAX;
    }
    let mut sum = 0.0;
    for &sample in pts {
        let mut best = f64::MAX;
        for i in 0..(verts.len() - 1) {
            best = best.min(point_to_segment_distance(sample, verts[i], verts[i + 1]));
        }
        if closed && verts.len() >= 3 {
            best = best.min(point_to_segment_distance(
                sample,
                verts[verts.len() - 1],
                verts[0],
            ));
        }
        sum += best;
    }
    sum / (pts.len() as f64)
}

fn bounding_diagonal(pts: &[Pt2]) -> f64 {
    if pts.is_empty() {
        return 0.0;
    }
    let (mut xmin, mut xmax) = (pts[0].x, pts[0].x);
    let (mut ymin, mut ymax) = (pts[0].y, pts[0].y);
    for &p in pts {
        xmin = xmin.min(p.x);
        xmax = xmax.max(p.x);
        ymin = ymin.min(p.y);
        ymax = ymax.max(p.y);
    }
    ((xmax - xmin).powi(2) + (ymax - ymin).powi(2)).sqrt()
}

fn angle_between(v1: Pt2, v2: Pt2) -> f64 {
    let len1 = (v1.x * v1.x + v1.y * v1.y).sqrt();
    let len2 = (v2.x * v2.x + v2.y * v2.y).sqrt();
    if len1 < 1e-12 || len2 < 1e-12 {
        return 0.0;
    }
    let dot = ((v1.x * v2.x + v1.y * v2.y) / (len1 * len2)).clamp(-1.0, 1.0);
    dot.acos()
}

/// Kåsa algebraic circle fit.
#[must_use]
pub fn fit_circle(pts: &[Pt2]) -> CircleFit {
    let mut result = CircleFit {
        residual: f64::MAX,
        ..Default::default()
    };
    if pts.len() < 3 {
        return result;
    }
    let n = pts.len() as f64;
    let (mut sx, mut sy, mut sx2, mut sy2, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut sx3, mut sy3, mut sx2y, mut sxy2) = (0.0, 0.0, 0.0, 0.0);
    for &p in pts {
        let (x, y) = (p.x, p.y);
        sx += x;
        sy += y;
        sx2 += x * x;
        sy2 += y * y;
        sxy += x * y;
        sx3 += x * x * x;
        sy3 += y * y * y;
        sx2y += x * x * y;
        sxy2 += x * y * y;
    }
    let a11 = 2.0 * (sx * sx - n * sx2);
    let a12 = 2.0 * (sx * sy - n * sxy);
    let a22 = 2.0 * (sy * sy - n * sy2);
    let b1 = sx * sx2 + sx * sy2 - n * (sx3 + sxy2);
    let b2 = sy * sx2 + sy * sy2 - n * (sx2y + sy3);
    let det = a11 * a22 - a12 * a12;
    if det.abs() < 1e-20 {
        return result;
    }
    let center = Pt2::new((b1 * a22 - b2 * a12) / det, (a11 * b2 - a12 * b1) / det);
    let radius = pts.iter().map(|&p| p.dist(center)).sum::<f64>() / n;
    let err_sum = pts.iter().map(|&p| (p.dist(center) - radius).abs()).sum::<f64>();
    result.center = center;
    result.radius = radius;
    result.residual = err_sum / n;
    result
}

/// Covariance-based rotated ellipse fit.
#[must_use]
pub fn fit_ellipse(pts: &[Pt2]) -> EllipseFit {
    let mut result = EllipseFit {
        residual: f64::MAX,
        ..Default::default()
    };
    if pts.len() < 5 {
        return result;
    }
    let c = centroid(pts);
    let n = pts.len() as f64;
    let (mut cxx, mut cxy, mut cyy) = (0.0, 0.0, 0.0);
    for &p in pts {
        let dx = p.x - c.x;
        let dy = p.y - c.y;
        cxx += dx * dx;
        cxy += dx * dy;
        cyy += dy * dy;
    }
    cxx /= n;
    cxy /= n;
    cyy /= n;

    let trace = cxx + cyy;
    let det = cxx * cyy - cxy * cxy;
    let disc = (trace * trace / 4.0 - det).max(0.0);
    let lambda1 = trace / 2.0 + disc.sqrt();
    let (mut dir_x, mut dir_y) = if cxy.abs() > 1e-12 {
        (lambda1 - cyy, cxy)
    } else if cxx >= cyy {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    let dir_len = (dir_x * dir_x + dir_y * dir_y).sqrt();
    if dir_len > 1e-12 {
        dir_x /= dir_len;
        dir_y /= dir_len;
    }

    let mut angle_rad = dir_y.atan2(dir_x);
    let (mut suu, mut suv, mut svv, mut ru, mut rv) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut sum_a, mut sum_b) = (0.0, 0.0);
    for &p in pts {
        let dx = p.x - c.x;
        let dy = p.y - c.y;
        let u = dx * dir_x + dy * dir_y;
        let v = -dx * dir_y + dy * dir_x;
        let u2 = u * u;
        let v2 = v * v;
        suu += u2 * u2;
        suv += u2 * v2;
        svv += v2 * v2;
        ru += u2;
        rv += v2;
        sum_a += u.abs();
        sum_b += v.abs();
    }
    let det_ab = suu * svv - suv * suv;
    let (mut semi_major, mut semi_minor) = if det_ab.abs() > 1e-18 {
        let a_inv2 = (ru * svv - rv * suv) / det_ab;
        let b_inv2 = (suu * rv - suv * ru) / det_ab;
        if a_inv2 > 1e-12 && b_inv2 > 1e-12 {
            (a_inv2.sqrt().recip(), b_inv2.sqrt().recip())
        } else {
            ((sum_a / n) * FRAC_PI_2, (sum_b / n) * FRAC_PI_2)
        }
    } else {
        ((sum_a / n) * FRAC_PI_2, (sum_b / n) * FRAC_PI_2)
    };
    if semi_major < semi_minor {
        std::mem::swap(&mut semi_major, &mut semi_minor);
        angle_rad += FRAC_PI_2;
    }
    if semi_major < 1e-12 || semi_minor < 1e-12 {
        return result;
    }

    let (ca, sa) = ((-angle_rad).cos(), (-angle_rad).sin());
    let mut err_sum = 0.0;
    for &p in pts {
        let dx = p.x - c.x;
        let dy = p.y - c.y;
        let u = dx * ca - dy * sa;
        let v = dx * sa + dy * ca;
        let norm = ((u * u) / (semi_major * semi_major) + (v * v) / (semi_minor * semi_minor)).sqrt();
        if norm >= 1e-12 {
            let ex = u - u / norm;
            let ey = v - v / norm;
            err_sum += (ex * ex + ey * ey).sqrt();
        }
    }

    result.center = c;
    result.semi_major = semi_major;
    result.semi_minor = semi_minor;
    result.angle_rad = angle_rad;
    result.residual = err_sum / n;
    result
}

/// Five-point outline star fit (10-vertex alternating outer peaks and inner valleys).
#[must_use]
pub fn fit_star_outline(pts: &[Pt2]) -> StarFit {
    let mut result = StarFit {
        residual: f64::MAX,
        ..Default::default()
    };
    if pts.len() < 10 {
        return result;
    }
    let samples = if pts.len() >= 2 && pts[0].dist(pts[pts.len() - 1]) < 1e-6 {
        &pts[..pts.len() - 1]
    } else {
        pts
    };
    if samples.len() < 10 {
        return result;
    }
    let c = centroid(samples);
    let polar: Vec<(f64, f64)> = samples
        .iter()
        .map(|&p| {
            let dx = p.x - c.x;
            let dy = p.y - c.y;
            (dy.atan2(dx), (dx * dx + dy * dy).sqrt())
        })
        .collect();

    let win = (samples.len() / 20).max(2);
    let mut extrema: Vec<(f64, f64, bool)> = Vec::new();
    for i in 0..polar.len() {
        let mut is_max = true;
        let mut is_min = true;
        for j in 1..=win {
            let prev = (i + polar.len() - j) % polar.len();
            let next = (i + j) % polar.len();
            if polar[prev].1 >= polar[i].1 || polar[next].1 >= polar[i].1 {
                is_max = false;
            }
            if polar[prev].1 <= polar[i].1 || polar[next].1 <= polar[i].1 {
                is_min = false;
            }
        }
        if is_max {
            extrema.push((polar[i].0, polar[i].1, true));
        }
        if is_min {
            extrema.push((polar[i].0, polar[i].1, false));
        }
    }
    extrema.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut merged: Vec<(f64, f64, bool)> = Vec::new();
    for e in extrema {
        if let Some(last) = merged.last_mut()
            && last.2 == e.2
            && (e.0 - last.0).abs() < PI / 8.0
        {
            if (e.2 && e.1 > last.1) || (!e.2 && e.1 < last.1) {
                *last = e;
            }
        } else {
            merged.push(e);
        }
    }

    let peaks = merged.iter().filter(|e| e.2).count();
    let valleys = merged.len() - peaks;
    if peaks != 5 || valleys != 5 {
        return result;
    }
    let outer_radius = merged.iter().filter(|e| e.2).map(|e| e.1).sum::<f64>() / 5.0;
    let inner_radius = merged.iter().filter(|e| !e.2).map(|e| e.1).sum::<f64>() / 5.0;
    let ratio = inner_radius / outer_radius.max(1e-9);
    if !(0.1..=0.85).contains(&ratio) {
        return result;
    }
    let rotation_rad = merged.iter().find(|e| e.2).map_or(0.0, |e| e.0);
    let sector = TAU / 10.0;
    let mut err_sum = 0.0;
    for &(ang, r) in &polar {
        let rel = (ang - rotation_rad).rem_euclid(TAU);
        let idx = ((rel / sector) as usize) % 10;
        let frac = (rel % sector) / sector;
        let expected_r = if idx.is_multiple_of(2) {
            outer_radius + frac * (inner_radius - outer_radius)
        } else {
            inner_radius + frac * (outer_radius - inner_radius)
        };
        err_sum += (r - expected_r).abs();
    }

    result.center = c;
    result.outer_radius = outer_radius;
    result.inner_radius = inner_radius;
    result.rotation_rad = rotation_rad;
    result.crossed = false;
    result.residual = err_sum / (samples.len() as f64);
    result
}

/// Detects a 5-point self-intersecting star drawn in one stroke ({5/2} pentagram: 5 outer tips).
#[must_use]
fn fit_crossed_star_from_vertices(pts: &[Pt2], verts: &[Pt2]) -> Option<StarFit> {
    if verts.len() != 5 {
        return None;
    }
    let c = centroid(verts);
    let radii: Vec<f64> = verts.iter().map(|&v| v.dist(c)).collect();
    let mean_r = radii.iter().sum::<f64>() / 5.0;
    if mean_r < 8.0 {
        return None;
    }
    if radii.iter().any(|&r| (r - mean_r).abs() / mean_r > 0.35) {
        return None;
    }

    // In a 5-stroke crossed star, consecutive tips span ~144° (4π/5) around the center.
    let mut total_abs_turn = 0.0;
    for i in 0..5 {
        let a = verts[i];
        let b = verts[(i + 1) % 5];
        let ang = angle_between(
            Pt2::new(a.x - c.x, a.y - c.y),
            Pt2::new(b.x - c.x, b.y - c.y),
        );
        if (ang - 0.8 * PI).abs() > 0.45 {
            return None;
        }
        total_abs_turn += ang;
    }
    if (total_abs_turn - 4.0 * PI).abs() > 1.2 {
        return None;
    }

    // Align canonical star so its top-most or first tip matches the user's drawn orientation.
    let a0 = (verts[0].y - c.y).atan2(verts[0].x - c.x);
    let mut ideal_verts = Vec::with_capacity(5);
    // Determine winding direction (clockwise vs counter-clockwise)
    let cross0 = (verts[0].x - c.x) * (verts[1].y - c.y) - (verts[0].y - c.y) * (verts[1].x - c.x);
    let dir = if cross0 >= 0.0 { 1.0 } else { -1.0 };
    for i in 0..5 {
        let theta = a0 + dir * (i as f64) * (4.0 * PI / 5.0);
        ideal_verts.push(Pt2::new(
            c.x + mean_r * theta.cos(),
            c.y + mean_r * theta.sin(),
        ));
    }

    let residual = mean_distance_to_segments(pts, &ideal_verts, true);
    Some(StarFit {
        center: c,
        outer_radius: mean_r,
        inner_radius: mean_r * 0.381_966,
        rotation_rad: a0,
        crossed: cross0 >= 0.0,
        residual,
    })
}

fn rdp_recurse(pts: &[Pt2], start: usize, end: usize, epsilon: f64, keep: &mut [bool]) {
    if end <= start + 1 {
        return;
    }
    let mut max_d = 0.0;
    let mut max_idx = start;
    for (i, &p) in pts.iter().enumerate().take(end).skip(start + 1) {
        let d = point_to_segment_distance(p, pts[start], pts[end]);
        if d > max_d {
            max_d = d;
            max_idx = i;
        }
    }
    if max_d > epsilon {
        keep[max_idx] = true;
        rdp_recurse(pts, start, max_idx, epsilon, keep);
        rdp_recurse(pts, max_idx, end, epsilon, keep);
    }
}

fn rdp_simplify_pt2(pts: &[Pt2], epsilon: f64) -> Vec<Pt2> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    rdp_recurse(pts, 0, pts.len() - 1, epsilon, &mut keep);
    pts.iter()
        .enumerate()
        .filter_map(|(i, &p)| keep[i].then_some(p))
        .collect()
}

fn fit_rectangle_from_quad(verts: &[Pt2], tol_rad: f64) -> Option<Vec<Pt2>> {
    if verts.len() != 4 {
        return None;
    }
    for i in 0..4 {
        let p0 = verts[i];
        let p1 = verts[(i + 1) % 4];
        let p2 = verts[(i + 2) % 4];
        let ang = angle_between(Pt2::new(p1.x - p0.x, p1.y - p0.y), Pt2::new(p2.x - p1.x, p2.y - p1.y));
        if (ang - FRAC_PI_2).abs() > tol_rad {
            return None;
        }
    }
    let c = centroid(verts);
    let e0 = Pt2::new(verts[1].x - verts[0].x, verts[1].y - verts[0].y);
    let e2 = Pt2::new(verts[2].x - verts[3].x, verts[2].y - verts[3].y);
    let mut ux = (e0.x + e2.x) * 0.5;
    let mut uy = (e0.y + e2.y) * 0.5;
    let u_len = (ux * ux + uy * uy).sqrt();
    if u_len < 1e-6 {
        return None;
    }
    ux /= u_len;
    uy /= u_len;
    // Snap rotation cleanly to axis if within 5°
    let ang_deg = uy.atan2(ux).to_degrees().rem_euclid(90.0);
    if !(5.0..=85.0).contains(&ang_deg) {
        let snapped = (uy.atan2(ux) / FRAC_PI_2).round() * FRAC_PI_2;
        ux = snapped.cos();
        uy = snapped.sin();
    }
    let vx = -uy;
    let vy = ux;
    let half_w = ((verts[0].dist(verts[1]) + verts[2].dist(verts[3])) * 0.25).max(4.0);
    let half_h = ((verts[1].dist(verts[2]) + verts[3].dist(verts[0])) * 0.25).max(4.0);
    Some(vec![
        Pt2::new(c.x - ux * half_w - vx * half_h, c.y - uy * half_w - vy * half_h),
        Pt2::new(c.x + ux * half_w - vx * half_h, c.y + uy * half_w - vy * half_h),
        Pt2::new(c.x + ux * half_w + vx * half_h, c.y + uy * half_w + vy * half_h),
        Pt2::new(c.x - ux * half_w + vx * half_h, c.y - uy * half_w + vy * half_h),
    ])
}

fn sample_circle(fit: CircleFit, count: usize) -> Vec<Pt2> {
    (0..=count)
        .map(|i| {
            let a = (i as f64 / count as f64) * TAU;
            Pt2::new(fit.center.x + fit.radius * a.cos(), fit.center.y + fit.radius * a.sin())
        })
        .collect()
}

fn sample_ellipse(fit: EllipseFit, count: usize) -> Vec<Pt2> {
    let (ca, sa) = (fit.angle_rad.cos(), fit.angle_rad.sin());
    (0..=count)
        .map(|i| {
            let a = (i as f64 / count as f64) * TAU;
            let u = fit.semi_major * a.cos();
            let v = fit.semi_minor * a.sin();
            Pt2::new(fit.center.x + u * ca - v * sa, fit.center.y + u * sa + v * ca)
        })
        .collect()
}

fn sample_polygon(verts: &[Pt2], samples_per_edge: usize) -> Vec<Pt2> {
    if verts.len() < 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let count = verts.len();
    for i in 0..count {
        let a = verts[i];
        let b = verts[(i + 1) % count];
        let start = usize::from(i > 0);
        for j in start..=samples_per_edge {
            let t = j as f64 / samples_per_edge as f64;
            out.push(Pt2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        }
    }
    out
}

fn sample_outline_star(fit: StarFit, samples_per_edge: usize) -> Vec<Pt2> {
    let mut verts = Vec::with_capacity(10);
    for i in 0..10 {
        let angle = fit.rotation_rad + (i as f64) * TAU / 10.0;
        let r = if i % 2 == 0 { fit.outer_radius } else { fit.inner_radius };
        verts.push(Pt2::new(
            fit.center.x + r * angle.cos(),
            fit.center.y + r * angle.sin(),
        ));
    }
    sample_polygon(&verts, samples_per_edge)
}

fn sample_crossed_star(fit: StarFit, samples_per_edge: usize) -> Vec<Pt2> {
    let dir = if fit.crossed { 1.0 } else { -1.0 };
    let mut verts = Vec::with_capacity(5);
    for i in 0..5 {
        let theta = fit.rotation_rad + dir * (i as f64) * (4.0 * PI / 5.0);
        verts.push(Pt2::new(
            fit.center.x + fit.outer_radius * theta.cos(),
            fit.center.y + fit.outer_radius * theta.sin(),
        ));
    }
    sample_polygon(&verts, samples_per_edge)
}

fn resample_open_uniform(pts: &[Pt2], target_count: usize) -> Vec<Pt2> {
    if pts.len() < 2 || target_count < 2 {
        return pts.to_vec();
    }
    let mut cum = Vec::with_capacity(pts.len());
    cum.push(0.0_f64);
    let mut total = 0.0_f64;
    for i in 1..pts.len() {
        total += pts[i - 1].dist(pts[i]);
        cum.push(total);
    }
    if total < 1e-6 {
        return vec![pts[0]];
    }
    let mut out = Vec::with_capacity(target_count);
    let mut seg = 0usize;
    let denom = (target_count - 1) as f64;
    for k in 0..target_count {
        let s = total * (k as f64) / denom;
        while seg + 1 < cum.len() && cum[seg + 1] < s {
            seg += 1;
        }
        let s0 = cum[seg];
        let s1 = cum[(seg + 1).min(cum.len() - 1)];
        let span = s1 - s0;
        let t = if span > 1e-9 { ((s - s0) / span).clamp(0.0, 1.0) } else { 0.0 };
        let a = pts[seg];
        let b = pts[(seg + 1).min(pts.len() - 1)];
        out.push(Pt2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
    }
    out
}

fn reorder_loop_at_farthest_corner(pts: &[Pt2], center: Pt2) -> Vec<Pt2> {
    let mut clean: Vec<Pt2> = Vec::with_capacity(pts.len());
    for &p in pts {
        if clean.last().is_none_or(|prev| prev.dist(p) > 1e-4) {
            clean.push(p);
        }
    }
    if clean.len() >= 2 && clean[0].dist(clean[clean.len() - 1]) < 1e-4 {
        clean.pop();
    }
    if clean.is_empty() {
        return pts.to_vec();
    }
    let mut far_idx = 0usize;
    let mut far_d = -1.0_f64;
    for (i, &p) in clean.iter().enumerate() {
        let d = p.dist(center);
        if d > far_d {
            far_d = d;
            far_idx = i;
        }
    }
    let n = clean.len();
    let mut loop_pts = Vec::with_capacity(n + 1);
    for off in 0..n {
        loop_pts.push(clean[(far_idx + off) % n]);
    }
    loop_pts.push(clean[far_idx]);
    loop_pts
}

fn vertex_chord_deviation(verts: &[Pt2], idx: usize) -> (f64, f64) {
    let n = verts.len();
    let prev = verts[(idx + n - 1) % n];
    let curr = verts[idx];
    let next = verts[(idx + 1) % n];
    let dev = point_to_segment_distance(curr, prev, next);
    let turn = angle_between(
        Pt2::new(curr.x - prev.x, curr.y - prev.y),
        Pt2::new(next.x - curr.x, next.y - curr.y),
    );
    (dev, turn)
}

fn prune_closed_polygon_vertices(verts: &mut Vec<Pt2>, diag: f64, eps: f64) {
    let min_edge = (diag * 0.045).max(eps);
    while verts.len() > 3 {
        let n = verts.len();
        let mut best_edge = None;
        let mut best_len = min_edge;
        for i in 0..n {
            let d = verts[i].dist(verts[(i + 1) % n]);
            if d < best_len {
                best_len = d;
                best_edge = Some(i);
            }
        }
        let Some(i) = best_edge else {
            break;
        };
        let j = (i + 1) % n;
        let (_, turn_i) = vertex_chord_deviation(verts, i);
        let (_, turn_j) = vertex_chord_deviation(verts, j);
        let drop = if turn_i <= turn_j { i } else { j };
        verts.remove(drop);
    }

    let flat_turn_rad = 28.0_f64.to_radians();
    while verts.len() > 3 {
        let mut weakest_idx = 0usize;
        let mut weakest_dev = f64::MAX;
        let mut weakest_turn = f64::MAX;
        for i in 0..verts.len() {
            let (dev, turn) = vertex_chord_deviation(verts, i);
            let norm_dev = dev / diag;
            if norm_dev < weakest_dev {
                weakest_dev = norm_dev;
                weakest_turn = turn;
                weakest_idx = i;
            }
        }
        if (weakest_dev < 0.045 && weakest_turn < flat_turn_rad) || weakest_dev < 0.022 {
            verts.remove(weakest_idx);
        } else {
            break;
        }
    }
}

fn best_triangle_from_quad(verts: &[Pt2], pts: &[Pt2]) -> Option<(Vec<Pt2>, f64)> {
    if verts.len() != 4 {
        return None;
    }
    let mut best: Option<(Vec<Pt2>, f64)> = None;
    for skip in 0..4 {
        let cand: Vec<Pt2> = verts
            .iter()
            .enumerate()
            .filter_map(|(i, &v)| (i != skip).then_some(v))
            .collect();
        let res = mean_distance_to_segments(pts, &cand, true);
        if best.as_ref().is_none_or(|(_, r)| res < *r) {
            best = Some((cand, res));
        }
    }
    best
}

/// Competitive shape classification ported from `krita-quickshape` + 5-stroke crossed-star support.
#[must_use]
pub fn classify_closed_shape(pts: &[Pt2], confidence_threshold: f64) -> Option<ClassifyResult> {
    if pts.len() < 6 {
        return None;
    }
    let diag = bounding_diagonal(pts);
    if diag < 16.0 || pts[0].dist(pts[pts.len() - 1]) / diag > 0.28 {
        return None;
    }

    // Resample uniformly along arc length so hold-endpoint clusters do not bias fits.
    let resampled = resample_open_uniform(pts, 80);
    let eval_pts = if resampled.len() >= 2
        && resampled[0].dist(resampled[resampled.len() - 1]) < 1e-3
    {
        &resampled[..resampled.len() - 1]
    } else {
        &resampled[..]
    };
    if eval_pts.len() < 5 {
        return None;
    }

    let score = |residual: f64| -> f64 { (1.0 - (residual / diag) * 16.0).max(0.0) };
    let mut best = ClassifyResult {
        kind: QuickShapeKind::None,
        confidence: 0.0,
        points: Vec::new(),
    };

    // 1. Circle (Kåsa)
    let cf = fit_circle(eval_pts);
    if cf.radius > 1e-4 {
        let conf = score(cf.residual);
        if conf > best.confidence {
            best = ClassifyResult {
                kind: QuickShapeKind::Circle,
                confidence: conf,
                points: sample_circle(cf, 64),
            };
        }
    }

    // 2. Rotated Ellipse (beats Circle only for noticeably non-circular aspect < 0.88)
    let ef = fit_ellipse(eval_pts);
    if ef.semi_major > 1e-4 && ef.semi_minor > 1e-4 && (ef.semi_minor / ef.semi_major) < 0.88 {
        let conf = score(ef.residual);
        if conf > best.confidence {
            best = ClassifyResult {
                kind: QuickShapeKind::Ellipse,
                confidence: conf,
                points: sample_ellipse(ef, 64),
            };
        }
    }

    // 3. 10-vertex outline Star (polar extrema)
    let sf = fit_star_outline(&resampled);
    if sf.residual < f64::MAX {
        let conf = score(sf.residual);
        if conf > best.confidence {
            best = ClassifyResult {
                kind: QuickShapeKind::Star,
                confidence: conf,
                points: sample_outline_star(sf, 6),
            };
        }
    }

    // 4. Polygon (Triangle, Rectangle, 10-vertex Star, 5-stroke Crossed Star, arbitrary Polygon)
    let epsilon = diag * 0.025;
    let loop_center = centroid(eval_pts);
    let ordered = reorder_loop_at_farthest_corner(pts, loop_center);
    let mut verts = rdp_simplify_pt2(&ordered, epsilon);
    if verts.len() >= 2 && verts[0].dist(verts[verts.len() - 1]) < 1e-3 {
        verts.pop();
    }
    prune_closed_polygon_vertices(&mut verts, diag, epsilon);
    let nv = verts.len();
    if nv >= 3 {
        let poly_res = mean_distance_to_segments(eval_pts, &verts, true);
        let poly_conf = score(poly_res);
        if nv == 5
            && let Some(cs) = fit_crossed_star_from_vertices(eval_pts, &verts)
        {
            let star_conf = score(cs.residual);
            if star_conf >= poly_conf.max(best.confidence) - 0.05
                && star_conf >= confidence_threshold
            {
                best = ClassifyResult {
                    kind: QuickShapeKind::Star,
                    confidence: star_conf.max(poly_conf),
                    points: sample_crossed_star(cs, 6),
                };
            }
        }

        let rect_tol_rad = 15.0_f64.to_radians();
        if nv == 3 {
            if poly_conf > best.confidence {
                best = ClassifyResult {
                    kind: QuickShapeKind::Triangle,
                    confidence: poly_conf,
                    points: sample_polygon(&verts, 6),
                };
            }
        } else if nv == 4 {
            let rect_candidate = fit_rectangle_from_quad(&verts, rect_tol_rad).and_then(|rv| {
                let r_conf = score(mean_distance_to_segments(eval_pts, &rv, true));
                (r_conf >= confidence_threshold - 0.04).then_some((rv, r_conf))
            });
            if let Some((rect_verts, rect_conf)) = rect_candidate {
                if rect_conf > best.confidence {
                    best = ClassifyResult {
                        kind: QuickShapeKind::Rectangle,
                        confidence: rect_conf,
                        points: sample_polygon(&rect_verts, 6),
                    };
                }
            } else {
                let adj_quad_conf = (poly_conf - 0.04).max(0.0);
                let tri_candidate = best_triangle_from_quad(&verts, eval_pts)
                    .map(|(tv, tr)| (tv, score(tr)));
                if let Some((tri_verts, tri_conf)) = tri_candidate
                    && tri_conf >= confidence_threshold
                    && tri_conf >= adj_quad_conf
                {
                    if tri_conf > best.confidence {
                        best = ClassifyResult {
                            kind: QuickShapeKind::Triangle,
                            confidence: tri_conf,
                            points: sample_polygon(&tri_verts, 6),
                        };
                    }
                } else if adj_poly_beats_best(adj_quad_conf, nv, &best, confidence_threshold) {
                    best = ClassifyResult {
                        kind: QuickShapeKind::Polygon,
                        confidence: adj_quad_conf,
                        points: sample_polygon(&verts, 6),
                    };
                }
            }
        } else if nv == 10 && is_alternating_star_polygon(&verts, loop_center) {
            if poly_conf > best.confidence {
                let (mut outer_s, mut inner_s) = (0.0, 0.0);
                for (i, &v) in verts.iter().enumerate() {
                    if i % 2 == 0 {
                        outer_s += v.dist(loop_center);
                    } else {
                        inner_s += v.dist(loop_center);
                    }
                }
                let star_fit = StarFit {
                    center: loop_center,
                    outer_radius: outer_s / 5.0,
                    inner_radius: inner_s / 5.0,
                    rotation_rad: (verts[0].y - loop_center.y).atan2(verts[0].x - loop_center.x),
                    crossed: false,
                    residual: poly_res,
                };
                best = ClassifyResult {
                    kind: QuickShapeKind::Star,
                    confidence: poly_conf,
                    points: sample_outline_star(star_fit, 6),
                };
            }
        } else {
            let penalty = match nv {
                5 => 0.08,
                6 => 0.12,
                7 => 0.18,
                _ => 0.25 + 0.04 * ((nv.saturating_sub(8)) as f64),
            };
            let adj_poly_conf = (poly_conf - penalty).max(0.0);
            if adj_poly_beats_best(adj_poly_conf, nv, &best, confidence_threshold) {
                best = ClassifyResult {
                    kind: QuickShapeKind::Polygon,
                    confidence: adj_poly_conf,
                    points: sample_polygon(&verts, 6),
                };
            }
        }
    }

    (best.kind != QuickShapeKind::None && best.confidence >= confidence_threshold).then_some(best)
}

fn adj_poly_beats_best(
    adj_conf: f64,
    nv: usize,
    best: &ClassifyResult,
    confidence_threshold: f64,
) -> bool {
    if nv >= 8 {
        return false;
    }
    if nv >= 7
        && matches!(best.kind, QuickShapeKind::Circle | QuickShapeKind::Ellipse)
        && best.confidence >= confidence_threshold
    {
        return false;
    }
    adj_conf > best.confidence
}

fn is_alternating_star_polygon(verts: &[Pt2], c: Pt2) -> bool {
    if verts.len() != 10 {
        return false;
    }
    let (mut outer_s, mut inner_s) = (0.0, 0.0);
    for (i, &v) in verts.iter().enumerate() {
        let r = v.dist(c);
        if i % 2 == 0 {
            outer_s += r;
        } else {
            inner_s += r;
        }
    }
    let mean_outer = outer_s / 5.0;
    let mean_inner = inner_s / 5.0;
    if mean_outer < 1e-4 || mean_inner < 1e-4 {
        return false;
    }
    let ratio = mean_inner / mean_outer;
    if !(0.1..=0.85).contains(&ratio) {
        return false;
    }
    verts.iter().enumerate().all(|(i, &v)| {
        let expected = if i % 2 == 0 { mean_outer } else { mean_inner };
        (v.dist(c) - expected).abs() / mean_outer <= 0.28
    })
}

/// Converts raw `StrokePoint`s into canonical shape `StrokePoint`s if recognized.
#[must_use]
pub fn classify_closed_stroke_points(raw: &[StrokePoint], pressure: f32) -> Option<(QuickShapeKind, Vec<StrokePoint>)> {
    let pts: Vec<Pt2> = raw
        .iter()
        .map(|p| Pt2::new(f64::from(p.x), f64::from(p.y)))
        .collect();
    let res = classify_closed_shape(&pts, 0.72)?;
    let p = pressure.clamp(0.1, 1.0);
    let out = res
        .points
        .into_iter()
        .enumerate()
        .map(|(i, pt)| StrokePoint {
            x: pt.x as f32,
            y: pt.y as f32,
            pressure: p,
            tilt_x: 0.0,
            tilt_y: 0.0,
            dt_ms: (i as u16).saturating_mul(6),
        })
        .collect();
    Some((res.kind, out))
}
