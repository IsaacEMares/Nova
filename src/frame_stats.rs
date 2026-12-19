//! Frame intervals at the app's update boundary, including waits for presentation.
//! Sampling is constant-time. Only the visible overlay calculates percentiles.
use super::*;

const WINDOW: usize = 120;
const SIXTY_HZ: f32 = 1000.0 / 60.0;

pub struct FrameHistory {
    ms: [f32; WINDOW],
    next: usize,
    len: usize,
    sum: f64,
    active: bool,
}

impl Default for FrameHistory {
    fn default() -> Self {
        Self {
            ms: [0.; WINDOW],
            next: 0,
            len: 0,
            sum: 0.,
            active: false,
        }
    }
}

impl FrameHistory {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn sample(&mut self, seconds: f32, active: bool) {
        let was_active = std::mem::replace(&mut self.active, active);
        let ms = seconds * 1000.;
        // Ignore the interval that spans startup or a return from an idle panel.
        if !active || !was_active || !ms.is_finite() || ms <= 0. {
            return;
        }
        self.sum += ms as f64 - self.ms[self.next] as f64;
        self.ms[self.next] = ms;
        self.next = (self.next + 1) % WINDOW;
        self.len = (self.len + 1).min(WINDOW);
    }

    fn mean(&self) -> f32 {
        (self.sum / self.len.max(1) as f64) as f32
    }

    pub fn fps(&self) -> f32 {
        if self.len == 0 {
            0.
        } else {
            1000. / self.mean()
        }
    }

    fn tail(&self) -> (f32, f32) {
        if self.len == 0 {
            return (0., 0.);
        }
        let mut sorted = self.ms;
        sorted[..self.len].sort_unstable_by(f32::total_cmp);
        (
            sorted[(self.len * 95).div_ceil(100) - 1],
            sorted[self.len - 1],
        )
    }

    pub fn draw(&self, p: &Painter, origin: Pos2, cpu: [f32; 3], wh: [u32; 2], batches: usize) {
        let panel = Rect::from_min_size(origin, vec2(244., 192.));
        p.rect_filled(panel, 9., Color32::from_rgba_unmultiplied(12, 22, 35, 234));
        let label = |x, y, align, value: String, size, color| {
            p.text(
                origin + vec2(x, y),
                align,
                value,
                FontId::monospace(size),
                color,
            );
        };
        let left = Align2::LEFT_CENTER;
        let right = Align2::RIGHT_CENTER;
        label(12., 20., left, format!("{:.0} fps", self.fps()), 18., MINT);
        label(
            232.,
            20.,
            right,
            format!("{:.2} ms avg", self.mean()),
            13.,
            Color32::WHITE,
        );
        let (p95, peak) = self.tail();
        let chart = Rect::from_min_max(origin + vec2(12., 38.), origin + vec2(232., 81.));
        p.rect_filled(chart, 3., Color32::from_black_alpha(100));
        let scale = chart.height() / (SIXTY_HZ * 2.).max(p95 * 1.15);
        let step = chart.width() / WINDOW as f32;
        for i in 0..self.len {
            let ms = self.ms[(self.next + WINDOW - self.len + i) % WINDOW];
            let bottom = chart.right_bottom() - vec2((self.len - i) as f32 * step - step * 0.5, 0.);
            let top = bottom - vec2(0., (ms * scale).min(chart.height()));
            let color = if ms > SIXTY_HZ * 2. {
                CORAL
            } else if ms > SIXTY_HZ * 1.05 {
                GOLD
            } else {
                MINT
            };
            p.line_segment([bottom, top], Stroke::new(step * 0.8, color));
        }
        p.hline(
            chart.x_range(),
            chart.bottom() - SIXTY_HZ * scale,
            Stroke::new(1_f32, Color32::from_white_alpha(125)),
        );
        label(12., 94., left, format!("P95  {p95:.1} ms"), 12., GOLD);
        label(232., 94., right, format!("Max  {peak:.1} ms"), 12., MUTED);
        for (i, (title, value)) in ["CPU update", "CPU batching", "CPU submit"]
            .into_iter()
            .zip(cpu)
            .enumerate()
        {
            let y = 115. + i as f32 * 17.;
            label(12., y, left, title.into(), 12., MUTED);
            label(
                232.,
                y,
                right,
                format!("{value:.2} ms"),
                12.,
                Color32::WHITE,
            );
        }
        label(
            12.,
            175.,
            left,
            format!("{} × {}", wh[0], wh[1]),
            12.,
            MUTED,
        );
        label(232., 175., right, format!("{batches} batches"), 12., MUTED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_history_skips_idle_startup_and_resume() {
        let mut f = FrameHistory::default();
        assert_eq!(f.fps(), 0.);
        f.sample(1., true);
        f.sample(0.010, true);
        f.sample(0.8, false);
        f.sample(0.1, true);
        f.sample(0.030, true);
        assert_eq!(f.len, 2);
        assert!((f.fps() - 50.).abs() < 0.001);
        assert_eq!(f.tail(), (30., 30.));
        f.reset();
        assert_eq!(f.tail(), (0., 0.));
    }

    #[test]
    fn rolling_percentiles_evict_old_frames() {
        let mut f = FrameHistory::default();
        f.sample(0.01, true);
        f.sample(1.0, true);
        for _ in 0..114 {
            f.sample(0.01, true);
        }
        for _ in 0..6 {
            f.sample(0.04, true);
        }
        assert_eq!(f.tail(), (10., 40.));
        assert!((f.mean() - 11.5).abs() < 0.001);
        f.sample(0.04, true);
        assert_eq!(f.tail(), (40., 40.));
    }
}
