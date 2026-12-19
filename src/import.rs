//! In-memory GLB 2.0 importer. Only the default static scene is imported.
//! Texture images are never opened. Materials use glTF's constant PBR factors.
use crate::{Id, Scene};
use glam::{Mat4, Vec3};
use gltf::{
    accessor::{DataType, Dimensions},
    mesh::{Mode, Semantic},
};

pub fn append(scene: &mut Scene, bytes: &[u8], name: &str) -> Result<Id, String> {
    if !(28..=32 * 1024 * 1024).contains(&bytes.len())
        || !bytes.starts_with(b"glTF")
        || bytes[8..12] != (bytes.len() as u32).to_le_bytes()
    {
        return Err("Expected a complete binary GLB file up to 32 MiB".into());
    }
    let glb = gltf::binary::Glb::from_slice(bytes).map_err(|e| e.to_string())?;
    let blob = glb.bin.as_deref().ok_or("Missing embedded BIN chunk")?;
    if glb.json.len() > 4 * 1024 * 1024
        || glb.json.len() + blob.len() + 28 != bytes.len()
        || glb.json.len() % 4 != 0
        || blob.len() % 4 != 0
    {
        return Err("Invalid or oversized GLB chunks".into());
    }
    let json: gltf::json::Root =
        gltf::json::deserialize::from_slice(&glb.json).map_err(|e| e.to_string())?;
    // The glTF validator reads POSITION metadata while validating primitives.
    // Guard these indices before passing user data into its validation hooks.
    if json.asset.version != "2.0"
        || json
            .meshes
            .iter()
            .flat_map(|m| &m.primitives)
            .flat_map(|p| p.attributes.values())
            .any(|a| a.value() >= json.accessors.len())
    {
        return Err("Unsupported GLB version or invalid accessor reference".into());
    }
    if json.buffers.len() != 1
        || json.buffers.iter().any(|b| b.uri.is_some())
        || json
            .images
            .iter()
            .any(|i| i.uri.is_some() || i.buffer_view.is_none() || i.mime_type.is_none())
    {
        return Err("Use a single embedded buffer with no external resources".into());
    }
    let doc = gltf::Document::from_json(json).map_err(|e| e.to_string())?;
    let len = doc.buffers().next().unwrap().length();
    if len > blob.len()
        || blob.len() - len > 3
        || doc
            .views()
            .any(|v| v.offset() > len || v.length() > len - v.offset())
    {
        return Err("Invalid GLB buffer bounds".into());
    }
    let mut draft = scene.clone();
    let group = draft.insert(0, name)?;
    draft.get_mut(group)?.kind = "Group".into();
    let source = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .ok_or("GLB has no scene")?;
    let mut stack: Vec<_> = source.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
    let mut seen = std::collections::HashSet::new();
    let mut remaining = 200_000usize;
    let mut source_budget = 1_000_000usize;
    while let Some((node, parent)) = stack.pop() {
        if !seen.insert(node.index()) || seen.len() > 8192 {
            return Err("Invalid or oversized scene hierarchy".into());
        }
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        if !world.is_finite() || world.row(3) != glam::Vec4::W {
            return Err("Invalid node transform".into());
        }
        stack.extend(node.children().map(|n| (n, world)));
        let Some(mesh) = node.mesh() else { continue };
        let label = node
            .name()
            .or_else(|| mesh.name())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Surface");
        let label: String = label.chars().take(100).collect();
        for p in mesh.primitives() {
            if node.skin().is_some()
                || p.morph_targets().next().is_some()
                || p.mode() != Mode::Triangles
            {
                return Err("Export static triangulated meshes without skins or morphs".into());
            }
            let pos = p.get(&Semantic::Positions).ok_or("Missing positions")?;
            let normal = p.get(&Semantic::Normals);
            let indices = p.indices();
            let count = indices.as_ref().unwrap_or(&pos).count();
            remaining = remaining
                .checked_sub(count)
                .ok_or("GLB exceeds 200,000 expanded vertices")?;
            source_budget = source_budget
                .checked_sub(pos.count())
                .ok_or("Too many source vertices")?;
            if count == 0
                || count % 3 != 0
                || pos.count() == 0
                || normal.as_ref().is_some_and(|n| n.count() != pos.count())
            {
                return Err("Invalid triangle or normal count".into());
            }
            for a in std::iter::once(&pos)
                .chain(normal.iter())
                .chain(indices.iter())
            {
                let view = a.view().ok_or("Missing data view")?;
                let stride = view.stride().unwrap_or(a.size());
                let end = (a.count() - 1)
                    .checked_mul(stride)
                    .and_then(|v| v.checked_add(a.offset()))
                    .and_then(|v| v.checked_add(a.size()));
                if stride < a.size()
                    || a.sparse().is_some()
                    || a.normalized()
                    || end.is_none_or(|e| e > view.length())
                {
                    return Err("Invalid or sparse vertex data".into());
                }
            }
            if std::iter::once(&pos)
                .chain(normal.iter())
                .any(|a| a.data_type() != DataType::F32 || a.dimensions() != Dimensions::Vec3)
                || indices.as_ref().is_some_and(|a| {
                    !matches!(a.data_type(), DataType::U8 | DataType::U16 | DataType::U32)
                        || a.dimensions() != Dimensions::Scalar
                })
            {
                return Err("Expected float XYZ data and unsigned indices".into());
            }
            let read = p.reader(|_| Some(blob));
            let points: Vec<_> = read
                .read_positions()
                .ok_or("Invalid positions")?
                .map(|v| world.transform_point3(v.into()))
                .collect();
            let normals: Vec<Vec3> = if normal.is_some() {
                read.read_normals()
                    .ok_or("Invalid normals")?
                    .map(Vec3::from)
                    .collect()
            } else {
                Vec::new()
            };
            if points.iter().chain(&normals).any(|v| !v.is_finite()) {
                return Err("Non-finite vertex data".into());
            }
            let mut order: Vec<u32> = if indices.is_some() {
                read.read_indices()
                    .ok_or("Invalid indices")?
                    .into_u32()
                    .collect()
            } else {
                (0..count as u32).collect()
            };
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for &i in &order {
                let v = *points.get(i as usize).ok_or("Mesh index out of range")?;
                lo = lo.min(v);
                hi = hi.max(v);
            }
            let size = (hi - lo).max(Vec3::splat(0.0001));
            let center = lo + (hi - lo) * 0.5;
            let normal_mat = world.inverse().transpose();
            let mirrored = world.determinant() < 0.;
            let mut out = Vec::with_capacity(count);
            for tri in order.chunks_exact_mut(3) {
                if mirrored {
                    tri.swap(1, 2);
                }
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| points[i as usize]);
                let Some(face) = (b - a).cross(c - a).try_normalize() else {
                    continue;
                };
                for &i in tri.iter() {
                    let q = (points[i as usize] - center) / size;
                    // Undo the node's inverse-transpose scale so lighting after
                    // normalization matches the source even for nonuniform scale.
                    let n = normals
                        .get(i as usize)
                        .and_then(|&v| normal_mat.transform_vector3(v).try_normalize())
                        .unwrap_or(face);
                    let n = (n * size).normalize_or_zero();
                    out.push([q.x, q.y, q.z, n.x, n.y, n.z]);
                }
            }
            if out.is_empty() {
                return Err("Empty or degenerate mesh".into());
            }
            let id = draft.insert(group, &format!("{label} {}", p.index() + 1))?;
            let n = draft.get_mut(id)?;
            n.kind = "Mesh".into();
            n.mesh = Some(out.into());
            n.scale = size.into();
            n.position = center.into();
            let m = p.material().pbr_metallic_roughness();
            let [r, g, b, _] = m.base_color_factor();
            n.color = [r, g, b].map(|x| {
                if x <= 0.0031308 {
                    12.92 * x
                } else {
                    1.055 * x.powf(1. / 2.4) - 0.055
                }
            });
            n.metallic = m.metallic_factor();
            n.roughness = m.roughness_factor();
        }
    }
    if remaining == 200_000 {
        return Err("No triangles found in GLB scene".into());
    }
    draft.validate()?;
    *scene = draft;
    Ok(group)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn triangle(last: u8) -> Vec<u8> {
        let mut json=br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"translation":[1,2,3],"children":[1]},{"mesh":0,"scale":[2,3,1]}],"buffers":[{"byteLength":39}],"bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":3}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},{"bufferView":1,"componentType":5121,"count":3,"type":"SCALAR"}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}]}"#.to_vec();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let mut b = Vec::from(*b"glTF");
        for x in [2u32, 68 + json.len() as u32, json.len() as u32] {
            b.extend(x.to_le_bytes())
        }
        b.extend(b"JSON");
        b.extend(json);
        b.extend(40u32.to_le_bytes());
        b.extend(b"BIN\0");
        for x in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
            b.extend(x.to_le_bytes())
        }
        b.extend([0, 1, last, 0]);
        b
    }
    #[test]
    fn glb_nested_indexed_triangle() {
        let mut scene = Scene::default();
        let group = append(&mut scene, &triangle(2), "Example").unwrap();
        let n = scene.get(group + 1).unwrap();
        assert_eq!(n.parent, group);
        let m = n.mesh.as_ref().unwrap();
        assert_eq!(m[0], [-0.5, -0.5, 0., 0., 0., 1.]);
        assert_eq!(n.position, [2., 3.5, 3.]);
        assert_eq!(&n.scale[..2], &[2., 3.]);
        assert_eq!(Scene::decode(&scene.try_encode().unwrap()).unwrap(), scene);
    }
    #[test]
    fn bad_glb_leaves_scene_alone() {
        let mut scene = Scene::default();
        assert!(append(&mut scene, &triangle(7), "Bad").is_err());
        assert!(append(&mut scene, &triangle(2)[..60], "Short").is_err());
        assert_eq!(scene, Scene::default());
    }
}
