//! Pointer hits and world-space transforms shared by the editor's insertion tools.
use super::*;
use glam::{EulerRot, Mat3, Quat};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub hit: Id,
    pub point: Vec3,
    pub normal: Vec3,
}

fn local_hit(node: &Node, model: Mat4, eye: Vec3, dir: Vec3, best: f32) -> Option<(f32, Vec3)> {
    let inv = model.inverse();
    let o = inv.transform_point3(eye);
    let d = inv.transform_vector3(dir);
    if !o.is_finite() || !d.is_finite() {
        return None;
    }
    let mut near = 0_f32;
    let mut far = best;
    for i in 0..3 {
        if d[i].abs() < 1e-10 {
            if o[i].abs() > 0.51 {
                return None;
            }
        } else {
            let a = (-0.51 - o[i]) / d[i];
            let b = (0.51 - o[i]) / d[i];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
    }
    if near > far {
        return None;
    }
    let (t, local_normal) = if node.kind == "Terrain" && node.mesh.is_some() {
        terrain::surface_hit(node.mesh.as_deref()?, model, eye, dir)?
    } else {
        // The terrain grid accelerator requires a regular grid. Imported triangles
        // have arbitrary order, even when the vertex count happens to match a grid.
        static SHAPES: OnceLock<[Vec<mesh::Vertex>; 6]> = OnceLock::new();
        let shape = mesh::shape(&node.kind);
        let geometry = if node.kind == "Mesh" {
            node.mesh.as_deref()?
        } else {
            &SHAPES.get_or_init(|| std::array::from_fn(mesh::mesh))[shape]
        };
        geometry
            .chunks_exact(3)
            .filter_map(|tri| terrain::intersect(tri, o, d).map(|t| (t, tri)))
            .filter(|(t, _)| *t > 0.001 && *t < best)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(t, tri)| (t, terrain::triangle_normal(tri)))?
    };
    let n = inv
        .transpose()
        .transform_vector3(local_normal)
        .try_normalize()?;
    Some((t, if n.dot(dir) > 0. { -n } else { n }))
}

pub fn ray(
    scene: &Scene,
    rt: &Runtime,
    eye: Vec3,
    dir: Vec3,
    depth: f32,
    surfaces_only: bool,
) -> Site {
    let mut site = Site {
        hit: 0,
        point: eye + dir * depth.max(1.),
        normal: Vec3::ZERO,
    };
    let mut best = 500.;
    for (id, model) in rt.matrices() {
        let Ok(n) = scene.get(id) else { continue };
        if matches!(n.kind.as_str(), "Environment" | "Group") {
            continue;
        }
        let helper = n.kind == "PointLight" || effects::KINDS.contains(&n.kind.as_str());
        if surfaces_only && helper {
            continue;
        }
        let model = if helper {
            Mat4::from_translation(model.w_axis.truncate()) * Mat4::from_scale(Vec3::splat(0.35))
        } else {
            model
        };
        if let Some((t, normal)) = local_hit(n, model, eye, dir, best) {
            if t > 0.001 && t < best {
                site = Site {
                    hit: id,
                    point: eye + dir * t,
                    normal,
                };
                best = t;
            }
        }
    }
    site
}

pub fn pointer(
    scene: &Scene,
    rt: &Runtime,
    cam: &Camera,
    r: Rect,
    pt: Pos2,
    surfaces_only: bool,
) -> Site {
    let (m, eye) = cam.matrix(r.aspect_ratio(), None);
    let xy = (pt - r.center()) * 2.;
    let dir = (m
        .inverse()
        .project_point3(Vec3::new(xy.x / r.width(), -xy.y / r.height(), 0.6))
        - eye)
        .normalize();
    let depth = eye.distance(cam.pivot) / dir.dot(cam.forward()).max(0.1);
    ray(scene, rt, eye, dir, depth, surfaces_only)
}

fn assign(n: &mut Node, parent: Mat4, world: Mat4) -> Result<bool, String> {
    let m = parent.inverse() * world;
    if !m.is_finite() {
        return Err("Parent transform cannot be inverted".into());
    }
    let a = m.x_axis.truncate();
    let b = m.y_axis.truncate();
    let c = m.z_axis.truncate();
    let invalid = "Degenerate parent transform";
    let x = a.try_normalize().ok_or(invalid)?;
    let z = x.cross(b).try_normalize().ok_or(invalid)?;
    let y = z.cross(x);
    let q = Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize();
    let (rx, ry, rz) = q.to_euler(EulerRot::XYZ);
    n.rotation = [rx, ry, rz].map(f32::to_degrees);
    n.position = m.w_axis.truncate().into();
    // With rotated nonuniform scales, exact reparenting can require shear.
    // Preserve translation and axis lengths, and report the approximation.
    let basis = parent * Mat4::from_quat(q);
    let mut exact = true;
    for (i, (target, axis)) in [world.x_axis, world.y_axis, world.z_axis]
        .into_iter()
        .zip([basis.x_axis, basis.y_axis, basis.z_axis])
        .enumerate()
    {
        n.scale[i] =
            target.length() / axis.length() * if i == 2 && z.dot(c) < 0. { -1. } else { 1. };
        exact &= (axis * n.scale[i] - target).length() < 0.0005 * target.length().max(1.);
    }
    Ok(exact)
}

pub fn reparent(scene: &Scene, rt: &Runtime, id: Id, parent: Id) -> Result<(Scene, bool), String> {
    let old = rt.world(id).ok_or("Unknown object")?;
    let mut next = scene.clone();
    next.reparent(id, parent)?;
    let exact = assign(
        next.get_mut(id)?,
        rt.world(parent).unwrap_or(Mat4::IDENTITY),
        old,
    )?;
    next.validate()?;
    Ok((next, exact))
}

pub fn place(
    draft: &mut Scene,
    rt: &Runtime,
    root: Id,
    parent: Id,
    site: Site,
    asset: bool,
) -> Result<(), String> {
    let mut world = draft.get(root)?.local_matrix();
    let mut offset = Vec3::ZERO;
    if asset {
        // Place the whole imported branch using its bounds, including models
        // whose authored origin is well away from their visible geometry.
        let mut members = HashSet::from([root]);
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for (id, m) in draft.world_matrices()? {
            let n = draft.get(id)?;
            if id != root && !members.contains(&n.parent) {
                continue;
            }
            members.insert(id);
            if matches!(n.kind.as_str(), "Group" | "PointLight" | "Environment") {
                continue;
            }
            let ext = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()).truncate() * 0.5;
            min = min.min(m.w_axis.truncate() - ext);
            max = max.max(m.w_axis.truncate() + ext);
        }
        if min.is_finite() {
            offset = world.w_axis.truncate() - (min + max) * 0.5
                + site.normal * site.normal.abs().dot((max - min) * 0.5);
        }
    } else {
        let n = draft.get(root)?;
        let lift = match n.kind.as_str() {
            "Terrain" | "Group" | "Fire" | "Fountain" => 0.,
            "Pickup" | "PointLight" | "Sparkles" => 1.,
            _ => site.normal.abs().dot(Vec3::from(n.scale).abs()) * 0.5,
        };
        offset = site.normal * lift;
    }
    world.w_axis = (site.point + offset).extend(1.);
    draft.reparent(root, parent)?;
    assign(
        draft.get_mut(root)?,
        rt.world(parent).unwrap_or(Mat4::IDENTITY),
        world,
    )?;
    draft.validate()
}

impl App {
    pub fn center_site(&self) -> Site {
        let (_, eye) = self
            .cam
            .matrix(self.ws.viewport.map_or(1.42, |r| r.aspect_ratio()), None);
        ray(
            &self.scene,
            &self.rt,
            eye,
            self.cam.forward(),
            eye.distance(self.cam.pivot),
            true,
        )
    }
    pub fn insert_at(
        &mut self,
        mut draft: Scene,
        id: Id,
        site: Site,
        asset: bool,
    ) -> Result<(), String> {
        let parent = self.selected;
        place(&mut draft, &self.rt, id, parent, site, asset)?;
        let dest = self
            .scene
            .get(parent)
            .map_or("Scene root", |n| n.name.as_str());
        let status = format!("Added {} under {dest}", draft.get(id)?.name);
        self.commit_branch(draft, id, status);
        Ok(())
    }
    fn commit_branch(&mut self, scene: Scene, id: Id, status: String) {
        self.record();
        self.scene = scene;
        self.rebake();
        self.select(id);
        self.status = status;
    }
    pub fn move_branch(&mut self, id: Id, parent: Id) {
        if self.scene.get(id).is_ok_and(|n| n.parent == parent) {
            return;
        }
        match reparent(&self.scene, &self.rt, id, parent) {
            Ok((draft, exact)) => {
                let status = if exact {
                    "Parent changed"
                } else {
                    "Parent changed. Nonuniform scale required approximate rotation."
                };
                self.commit_branch(draft, id, status.into());
            }
            Err(e) => self.status = e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn approx(a: Vec3, b: Vec3) {
        assert!(a.distance(b) < 0.001, "{a:?} != {b:?}");
    }
    #[test]
    fn ray_picks_front_face_and_empty_space_has_a_camera_relative_fallback() {
        let mut scene = Scene::default();
        let id = scene.insert(0, "Wall").unwrap();
        let rt = scene.bake().unwrap();
        let front = ray(&scene, &rt, Vec3::Z * 5., -Vec3::Z, 4., true);
        assert_eq!(front.hit, id);
        approx(front.normal, Vec3::Z);
        approx(front.point, Vec3::Z * 0.5);
        let free = ray(&scene, &rt, Vec3::Z * 5., Vec3::X, 4., true);
        assert_eq!(free.hit, 0);
        approx(free.point, Vec3::new(4., 0., 5.));
    }
    #[test]
    fn pick_arbitrary_glb_triangles_without_a_terrain_grid() {
        let mut scene = Scene::default();
        let id = scene.insert(0, "Mesh").unwrap();
        let n = scene.get_mut(id).unwrap();
        n.kind = "Mesh".into();
        n.mesh = Some(
            vec![
                [-0.5, -0.5, 0., 0., 0., 1.],
                [0.5, -0.5, 0., 0., 0., 1.],
                [0., 0.5, 0., 0., 0., 1.],
            ]
            .into(),
        );
        let rt = scene.bake().unwrap();
        assert_eq!(ray(&scene, &rt, Vec3::Z * 3., -Vec3::Z, 4., true).hit, id);
        assert_eq!(
            ray(&scene, &rt, Vec3::new(0.4, 0.4, 3.), -Vec3::Z, 4., true).hit,
            0
        );
    }
    #[test]
    fn cube_placed_on_surface_under_scaled_translated_parent() {
        let mut s = blank();
        let parent = s.insert(0, "Holder").unwrap();
        let n = s.get_mut(parent).unwrap();
        n.kind = "Group".into();
        n.position = [2., 8., 4.];
        n.scale = [5., 2., 6.];
        n.rotation = [0., 90., 0.];
        let rt = s.bake().unwrap();
        let site = ray(&s, &rt, Vec3::new(4., 6., 2.), -Vec3::Y, 4., true);
        let id = s.insert(0, "New cube").unwrap();
        place(&mut s, &rt, id, parent, site, false).unwrap();
        assert_eq!(s.get(id).unwrap().parent, parent);
        let w = s.bake().unwrap().world(id).unwrap();
        approx(w.w_axis.truncate(), Vec3::new(4., 0.5, 2.));
        approx(w.x_axis.truncate(), Vec3::X);
        approx(w.y_axis.truncate(), Vec3::Y);
    }
    #[test]
    fn reparent_keeps_children_in_place_and_rejects_cycles() {
        let mut s = Scene::default();
        let id = s.insert(0, "Branch").unwrap();
        let child = s.insert(id, "Leaf").unwrap();
        let parent = s.insert(0, "New parent").unwrap();
        s.get_mut(child).unwrap().position = [1., -2., 4.];
        let n = s.get_mut(parent).unwrap();
        n.position = [2., 3., 8.];
        n.rotation = [17., -80., 24.];
        n.scale = [4.; 3];
        let rt = s.bake().unwrap();
        assert!(reparent(&s, &rt, id, id).is_err());
        assert!(reparent(&s, &rt, id, child).is_err());
        let (moved, exact) = reparent(&s, &rt, id, parent).unwrap();
        assert!(exact);
        let next = moved.bake().unwrap();
        approx(
            next.world(child).unwrap().w_axis.truncate(),
            Vec3::new(1., -2., 4.),
        );
        let (back, _) = reparent(&moved, &next, id, 0).unwrap();
        assert_eq!(back.get(id).unwrap().parent, 0);
        assert_eq!(back.get(child).unwrap().parent, id);
    }
    #[test]
    fn offset_model_lands_on_drop_point_as_a_unit() {
        let mut s = blank();
        let rt = s.bake().unwrap();
        let root = s.insert(0, "Group").unwrap();
        s.get_mut(root).unwrap().kind = "Group".into();
        let sub = s.insert(root, "Geometry").unwrap();
        s.get_mut(sub).unwrap().position = [45., 12., -3.];
        let site = Site {
            hit: 1,
            point: Vec3::new(3., 0., 4.),
            normal: Vec3::Y,
        };
        place(&mut s, &rt, root, 1, site, true).unwrap();
        assert_eq!(s.get(root).unwrap().parent, 1);
        approx(
            s.bake().unwrap().world(sub).unwrap().w_axis.truncate(),
            Vec3::new(3., 0.5, 4.),
        );
    }
    #[test]
    fn output_history_is_bounded() {
        let mut ws = Workspace::default();
        for k in 0..151 {
            ws.report(true, k.to_string());
        }
        assert_eq!(ws.console.len(), 100);
        assert_eq!(ws.console.first().unwrap().1, "51");
        assert_eq!(ws.console.last().unwrap().1, "150");
    }
}
