//! Scene lighting settings use one serializable environment node. The
//! node stores elevation and azimuth in its X and Y rotation channels.
//! Its dimensions encode sun intensity, ambient fill and fog range.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub elevation: f32,
    pub heading: f32,
    pub color: [f32; 3],
    pub intensity: f32,
    pub fill: f32,
    pub range: f32,
}
impl Default for Light {
    fn default() -> Self {
        Self {
            elevation: 53.,
            heading: -47.,
            color: [1., 0.91, 0.76],
            intensity: 1.,
            fill: 1.,
            range: 85.,
        }
    }
}
impl Light {
    pub fn from(n: &Node) -> Self {
        Self {
            elevation: n.rotation[0].clamp(5., 88.),
            heading: n.rotation[1],
            color: n.color,
            intensity: n.scale[0].clamp(0.01, 3.),
            fill: n.scale[1].clamp(0.04, 2.),
            range: n.scale[2].clamp(16., 450.),
        }
    }
    pub fn direction(&self) -> Vec3 {
        let (s, c) = self.elevation.to_radians().sin_cos();
        let (x, z) = self.heading.to_radians().sin_cos();
        Vec3::new(c * x, s, c * z)
    }
    fn apply(self, n: &mut Node) {
        n.kind = "Environment".into();
        n.rotation = [self.elevation, self.heading, 0.];
        n.color = self.color;
        n.scale = [self.intensity, self.fill, self.range];
        n.solid = false;
    }
}
impl App {
    pub fn set_dusk(&mut self) {
        let id = self.scene.insert(0, "Environment").unwrap();
        Light {
            elevation: 15.,
            heading: -138.,
            color: [1., 0.45, 0.17],
            intensity: 1.65,
            fill: 0.59,
            range: 69.,
        }
        .apply(self.scene.get_mut(id).unwrap());
        self.rebake();
    }
    pub fn lighting(&mut self, ui: &mut Ui) {
        let found = self
            .scene
            .iter()
            .find(|(_, n)| n.kind == "Environment")
            .map(|(id, n)| (id, Light::from(n)));
        let original = found.map(|x| x.1).unwrap_or_default();
        let mut sun = original;
        ui.label(RichText::new("LIGHTING").strong().size(11.).color(MUTED));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Day").clicked() {
                sun = Light::default()
            }
            if ui.button("Dusk").clicked() {
                sun = Light {
                    elevation: 15.,
                    heading: -138.,
                    color: [1., 0.45, 0.17],
                    intensity: 1.65,
                    fill: 0.59,
                    range: 69.,
                }
            }
            if ui.button("Moonlight").clicked() {
                sun = Light {
                    elevation: 35.,
                    heading: 114.,
                    color: [0.3, 0.57, 1.],
                    intensity: 0.58,
                    fill: 0.18,
                    range: 103.,
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Sunlight");
            let mut c = sun.color.map(|v| (v * 255.).round() as u8);
            if ui.color_edit_button_srgb(&mut c).changed() {
                sun.color = c.map(|v| v as f32 / 255.)
            }
        });
        ui.spacing_mut().slider_width = (ui.available_width() - 112.).max(68.);
        ui.add(
            Slider::new(&mut sun.elevation, 5.0..=88.)
                .suffix("°")
                .text("Altitude"),
        );
        ui.add(
            Slider::new(&mut sun.heading, -180.0..=180.)
                .suffix("°")
                .text("Heading"),
        );
        ui.add(Slider::new(&mut sun.intensity, 0.01..=3.).text("Strength"));
        ui.add(Slider::new(&mut sun.fill, 0.04..=2.).text("Ambient"));
        ui.add(Slider::new(&mut sun.range, 16.0..=450.).text("Fog end"));
        if original != sun {
            self.record();
            let id = if let Some((id, _)) = found {
                id
            } else {
                self.scene.insert(0, "Environment").unwrap()
            };
            sun.apply(self.scene.get_mut(id).unwrap());
            self.rebake();
        }
    }
}
