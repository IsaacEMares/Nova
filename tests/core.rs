use scene_lab::*;
fn demo() -> Scene {
    Scene::decode(include_str!("../harbor.scene")).unwrap()
}
fn pos(r: &Runtime, id: Id) -> Vec3 {
    r.rows().find(|v| v.0 == id).unwrap().2
}
#[test]
fn play_isolated() {
    let s = demo();
    let mut r = s.bake().unwrap();
    for _ in 0..120 {
        r.tick()
    }
    assert!(pos(&r, 3)[0].abs() < 0.0001);
    assert_eq!(pos(&r, 3)[1], 3.);
    assert_eq!(pos(&r, 4)[0], 8.);
    assert_eq!(pos(&s.bake().unwrap(), 3)[0], -4.)
}
#[test]
fn cycle_rejected() {
    let mut s = demo();
    let before = s.encode();
    assert!(s.reparent(1, 3).is_err());
    assert_eq!(before, s.encode())
}
#[test]
fn parent_after_child() {
    let mut s = demo();
    s.reparent(3, 4).unwrap();
    assert_eq!(pos(&s.bake().unwrap(), 3), [8., 3., 0.])
}
#[test]
fn stable_ids() {
    let mut s = demo();
    assert!(s.remove_leaf(2).is_err());
    s.remove_leaf(5).unwrap();
    let mut loaded = Scene::decode(&s.encode()).unwrap();
    assert_eq!(loaded.insert(1, "A B").unwrap(), 6);
    assert_eq!(loaded.get(3).unwrap().name, "Mast light")
}
#[test]
fn invalid_scenes() {
    for bad in [
        "1 1 0 0 0 0 0 0 x",
        "1 8 0 0 0 0 0 0 x",
        "1 0 NaN 0 0 0 0 0 x",
        "1 0 0 0 0 0 0 0 x\n1 0 0 0 0 0 0 0 y",
    ] {
        assert!(Scene::decode(&format!("scene-v1 3\n{bad}")).is_err())
    }
}
#[test]
fn empty() {
    assert_eq!(Scene::default().bake().unwrap().rows().count(), 0)
}

#[test]
fn legacy_scene_and_extended_scene_round_trip() {
    let mut scene = demo();
    assert_eq!(scene.get(3).unwrap().scale, [1.; 3]);
    let node = scene.get_mut(3).unwrap();
    node.name = "Pier № 2 — 晚上".into();
    node.kind = "CustomLantern".into();
    node.rotation = [12.25, -34., 56.];
    node.scale = [0.4, 2., 3.];
    node.color = [1., 0.5, 0.75];
    node.metallic = 0.875;
    node.roughness = 0.125;
    node.solid = true;
    let saved = scene.try_encode().unwrap();
    assert!(saved.starts_with("scene-v3 "));
    assert_eq!(Scene::decode(&saved.replace('\n', "\r\n")).unwrap(), scene);
    assert!(Scene::decode(&saved.replace("1 CustomLantern", "2 CustomLantern")).is_err());
}
#[test]
fn legacy_material_defaults_and_point_light_round_trip() {
    let old = "scene-v2 2\n1 0 1 2 3 0 0 0 10 20 30 1 2 1 0.1 0.5 0.9 1 Cube Painted steel";
    for scene in [demo(), Scene::decode(old).unwrap()] {
        for (_, n) in scene.iter() {
            assert_eq!((n.metallic, n.roughness), (0., 0.75));
        }
        assert_eq!(Scene::decode(&scene.try_encode().unwrap()).unwrap(), scene);
    }
    let mut scene = Scene::decode(old).unwrap();
    let n = scene.get(1).unwrap();
    assert!(n.solid);
    assert_eq!(n.kind, "Cube");
    assert_eq!(n.name, "Painted steel");
    assert_eq!(n.color, [0.1, 0.5, 0.9]);
    assert!(KINDS.contains(&"PointLight"));
    let id = scene.insert(0, "Lamp").unwrap();
    let lamp = scene.get_mut(id).unwrap();
    lamp.kind = "PointLight".into();
    lamp.metallic = 1.;
    lamp.roughness = 0.;
    assert_eq!(Scene::decode(&scene.try_encode().unwrap()).unwrap(), scene);
}
#[test]
fn material_validation_rejects_invalid_edits_and_imports() {
    let mut scene = demo();
    for invalid in [f32::NAN, f32::INFINITY, -0.01, 1.01] {
        for (metallic, roughness) in [(invalid, 0.), (1., invalid)] {
            let n = scene.get_mut(1).unwrap();
            n.metallic = metallic;
            n.roughness = roughness;
            assert!(scene.try_encode().is_err());
            assert!(Scene::decode(&scene.encode()).is_err());
        }
    }
}
#[test]
fn composed_world_transform_applies_parent_rotation_and_scale() {
    let mut s = Scene::default();
    let child = s.insert(0, "Child").unwrap();
    let parent = s.insert(0, "Parent").unwrap();
    s.reparent(child, parent).unwrap();
    let p = s.get_mut(parent).unwrap();
    p.position = [3., 4., 5.];
    p.rotation = [0., 0., 90.];
    p.scale = [2., 3., 1.];
    s.get_mut(child).unwrap().position = [1., 2., 0.];
    let mut r = s.bake().unwrap();
    assert_eq!(
        r.matrices().collect::<Vec<_>>(),
        s.world_matrices().unwrap()
    );
    for (actual, expected) in pos(&r, child).into_iter().zip([-3., 6., 5.]) {
        assert!((actual - expected).abs() < 1e-5);
    }
    r.set_position(child, [0., 0., 0.]).unwrap();
    r.sync();
    assert_eq!(pos(&r, child), [3., 4., 5.]);
}
#[test]
fn validates_direct_edits() {
    let mut scene = demo();
    scene.get_mut(3).unwrap().scale[1] = 0.;
    assert!(scene.try_encode().is_err());
    scene.get_mut(3).unwrap().scale[1] = 1.;
    scene.get_mut(4).unwrap().kind = "bad kind".into();
    assert!(scene.validate().is_err());
    scene.get_mut(4).unwrap().kind = "Goal".into();
    scene.get_mut(4).unwrap().color[0] = f32::NAN;
    assert!(scene.validate().is_err());
    scene.get_mut(4).unwrap().color = [0.; 3];
    scene.get_mut(1).unwrap().parent = 3;
    assert!(scene.validate().is_err());
    assert!(scene.reparent(4, 3).is_err());
}
#[test]
fn edits_and_runtime_copy_keep_hierarchies_separate() {
    let mut scene = demo();
    let copied = scene.duplicate_subtree(2).unwrap();
    assert_eq!(scene.get(copied).unwrap().parent, 1);
    assert_eq!(scene.get(copied + 1).unwrap().parent, copied);
    assert_eq!(scene.remove_subtree(2).unwrap(), 2);
    assert_eq!(scene.len(), 5);
    assert!(scene.get(2).is_err());
    assert!(scene.remove_subtree(0).is_err());
    assert!(scene.get(copied + 1).is_ok());
    assert!(scene.insert(0, "New root").unwrap() > copied + 1);
}
#[test]
fn dirty_roots_cover_only_changed_subtrees() {
    let mut r = demo().bake().unwrap();
    assert_eq!(r.changed_matrices().count(), 5);
    let stats = r.profiled_tick();
    assert_eq!(stats.movers, 1);
    assert_eq!(stats.transforms_updated, 2);
    assert_eq!(
        r.changed_matrices().map(|v| v.0).collect::<Vec<_>>(),
        [2, 3]
    );
    r.set_position(3, [0., 9., 0.]).unwrap();
    r.set_position(2, [2., 0., 0.]).unwrap();
    r.set_position(2, [3., 0., 0.]).unwrap();
    r.sync();
    assert_eq!(pos(&r, 3), [3., 9., 0.]);
    assert_eq!(r.changed_matrices().count(), 2);
    r.sync();
    assert_eq!(r.changed_matrices().count(), 0);
}
#[test]
fn runtime_component_changes_are_local_to_play() {
    let scene = demo();
    let mut r = scene.bake().unwrap();
    assert_eq!(r.detach::<Velocity>(2), Some(Velocity([2., 0., 0.])));
    r.attach(4, Velocity([60., 0., 0.])).unwrap();
    r.tick();
    assert_eq!(r.local(4), Some([9., 0., 0.]));
    assert_eq!(r.local(2), Some([-4., 0., 0.]));
    assert_eq!(scene.get(4).unwrap().velocity, [0.; 3]);
    assert!(r.attach(0, Velocity([1.; 3])).is_err());
}
#[test]
fn component_reuse_clone_and_scoped_jobs() {
    #[derive(Clone, Debug, PartialEq)]
    struct Health(u32);
    let mut s = Scene::default();
    for _ in 0..1025 {
        s.insert(0, "Agent").unwrap();
    }
    let mut a = s.bake().unwrap();
    a.register::<Health>();
    for (id, _) in s.iter() {
        a.attach(id, Health(10)).unwrap();
    }
    assert_eq!(a.detach::<Health>(1), Some(Health(10)));
    a.component_mut::<Health>(1025).unwrap().0 = 9;
    assert_eq!(a.component::<Health>(1025), Some(&Health(9)));
    a.attach(1, Health(5)).unwrap();
    let mut b = a.clone();
    a.run_system::<Health>(1, |id, h| h.0 += id as u32);
    assert_eq!(b.component::<Health>(1), Some(&Health(5)));
    b.run_system::<Health>(4, |id, h| h.0 += id as u32);
    assert!(a.query::<Health>().eq(b.query::<Health>()));
    assert_eq!(b.component::<Health>(1), Some(&Health(6)));
    assert_eq!(b.query::<Health>().count(), 1025);
}

const TRIANGLE: [[f32; 6]; 3] = [
    [-0.51, -0.5, 0., 0., 0., 1.],
    [0.51, -0.5, 0., 0., 0., 1.],
    [0., 0.5, -0., 0., 0., 1.],
];

#[test]
fn embedded_mesh_round_trip_and_shared_instances() {
    use std::sync::Arc;
    let mut scene = demo();
    assert!(!KINDS.contains(&"Mesh"));
    let n = scene.get_mut(3).unwrap();
    n.kind = "Mesh".into();
    n.metallic = 0.5;
    n.roughness = 0.6;
    n.solid = true;
    assert!(scene.try_encode().unwrap().starts_with("scene-v3 "));
    scene.get_mut(3).unwrap().mesh = Some(Arc::from(TRIANGLE));
    let copy = scene.duplicate_subtree(3).unwrap();
    let text = scene.try_encode().unwrap();
    assert!(text.starts_with("scene-v4 "));
    assert!(text.contains(" @3 "));
    let loaded = Scene::decode(&text).unwrap();
    assert_eq!(scene, loaded);
    assert_eq!(text, loaded.try_encode().unwrap());
    let original = loaded.get(3).unwrap().mesh.as_ref().unwrap();
    assert_eq!(original[2][2].to_bits(), (-0f32).to_bits());
    assert!(Arc::ptr_eq(
        original,
        loaded.get(copy).unwrap().mesh.as_ref().unwrap()
    ));
    for bad in ["@1", "@0", "@3.2", "@999", "@", "invalid", "00"] {
        assert!(Scene::decode(&text.replace(" @3 ", &format!(" {bad} "))).is_err());
    }
}

#[test]
fn mesh_validation_on_save_and_on_import() {
    let mut scene = demo();
    let mut malformed = vec![vec![], vec![TRIANGLE[0]; 2], vec![TRIANGLE[0]; 4]];
    for (axis, value) in [
        (0, 0.511),
        (2, -0.511),
        (1, f32::NAN),
        (4, f32::INFINITY),
        (5, 0.),
    ] {
        let mut triangle = TRIANGLE.to_vec();
        triangle[0][axis] = value;
        malformed.push(triangle);
    }
    for vertices in malformed {
        scene.get_mut(3).unwrap().mesh = Some(vertices.into());
        assert!(scene.try_encode().is_err());
        assert!(Scene::decode(&scene.encode()).is_err());
    }
    scene.get_mut(3).unwrap().mesh = Some(vec![TRIANGLE[0]; 200_001].into());
    assert!(scene.validate().is_err());
    scene.get_mut(3).unwrap().mesh = Some(TRIANGLE.into());
    let valid = scene.try_encode().unwrap();
    let bits = format!("{:08x}", TRIANGLE[0][0].to_bits());
    assert!(Scene::decode(&valid.replacen(&bits, "x0000000", 1)).is_err());
    assert!(Scene::decode(&valid.replacen(&bits, "ø000000", 1)).is_err());
}
