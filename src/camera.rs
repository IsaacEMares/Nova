use crate::Game;
use eframe::egui::*;
use glam::{Mat4, Vec3};
#[derive(Clone, Copy)]
pub struct Camera {
    pub pivot: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            pivot: Vec3::new(0., 2.3, -1.),
            yaw: -0.464,
            pitch: 0.38,
            dist: 28.9,
        }
    }
}
impl Camera {
    pub fn forward(&self) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        let (p, h) = self.pitch.sin_cos();
        Vec3::new(s * h, -p, -c * h)
    }
    pub fn orbit(&mut self, delta: Vec2) {
        self.yaw += delta.x * 0.006;
        self.pitch = (self.pitch + delta.y * 0.005).clamp(-1.5, 1.55);
    }
    pub fn pan(&mut self, delta: Vec2, h: f32) {
        let f = self.forward();
        let right = f.cross(Vec3::Y).normalize();
        self.pivot += (right * (-delta.x) + right.cross(f) * delta.y) * self.dist * 0.93 / h;
    }
    pub fn matrix(&self, aspect: f32, game: Option<&Game>) -> (Mat4, Vec3) {
        let f = self.forward();
        let mut dist = self.dist;
        if let Some(g) = game {
            dist = g
                .camera_distance(self.pivot, self.pivot - f * dist)
                .max(0.35)
        } else {
            dist *= (1.42 / aspect).max(1.0)
        }
        let eye = self.pivot - f * dist;
        let view = Mat4::look_at_rh(eye, self.pivot, Vec3::Y);
        (
            Mat4::perspective_rh(
                if game.is_some() { 60f32 } else { 50f32 }.to_radians(),
                aspect,
                0.045,
                500.,
            ) * view,
            eye,
        )
    }
}
pub fn screen(m: Mat4, r: Rect, p: Vec3) -> Option<Pos2> {
    let clip = m * p.extend(1.);
    if clip.w < 0.045 {
        return None;
    }
    Some(r.center() + 0.5 * vec2(r.width() * clip.x, -r.height() * clip.y) / clip.w)
}
pub const AXES: [Color32; 3] = [
    Color32::from_rgb(255, 102, 109),
    Color32::from_rgb(98, 231, 159),
    Color32::from_rgb(88, 159, 255),
];
pub fn gizmo(
    painter: &Painter,
    r: Rect,
    m: Mat4,
    model: Mat4,
    eye: Vec3,
    pointer: Option<Pos2>,
    tool: usize,
) -> Option<(usize, Vec2)> {
    let p = model.w_axis.truncate();
    let base = screen(m, r, p)?;
    let length = eye.distance(p) * 58. / r.height();
    let mut hit = None;
    for (i, axis) in [Vec3::X, Vec3::Y, Vec3::Z].iter().enumerate() {
        let Some(tip) = screen(m, r, p + *axis * length) else {
            continue;
        };
        let segment = tip - base;
        let len = segment.length();
        if len < 6. {
            continue;
        }
        let hovered = pointer.is_some_and(|pt| {
            let v = pt - base;
            (v - segment * (v.dot(segment) / segment.length_sq()).clamp(0.15, 1.)).length() < 8.
        });
        if hovered {
            hit = Some((i, segment / length));
        }
        let color = if hovered { Color32::WHITE } else { AXES[i] };
        painter.line_segment(
            [base, tip],
            Stroke::new(4_f32, Color32::from_black_alpha(90)),
        );
        painter.line_segment([base, tip], Stroke::new(2.5_f32, color));
        match tool {
            1 => {
                painter.circle_stroke(tip, 6., Stroke::new(2.5_f32, color));
            }
            2 => {
                painter.rect_filled(Rect::from_center_size(tip, Vec2::splat(9.)), 1., color);
            }
            _ => {
                painter.circle_filled(tip, 4., color);
            }
        }
    }
    painter.circle_filled(base, 3.5, Color32::WHITE);
    hit
}
pub fn grid(p: &Painter, r: Rect, m: Mat4, pivot: Vec3) {
    let center = Vec3::new(pivot.x.round(), 0., pivot.z.round());
    for (along, across) in [(Vec3::Z, Vec3::X), (Vec3::X, Vec3::Z)] {
        for i in -18..=18 {
            let middle = center + across * (i as f32);
            let alpha = if (middle.dot(across) as i32) % 5 == 0 {
                105
            } else {
                42
            };
            let stroke = Stroke::new(1_f32, Color32::from_white_alpha(alpha));
            for k in -18..18 {
                let a = middle + along * k as f32;
                if let (Some(start), Some(end)) = (screen(m, r, a), screen(m, r, a + along)) {
                    p.line_segment([start, end], stroke);
                }
            }
        }
    }
}
