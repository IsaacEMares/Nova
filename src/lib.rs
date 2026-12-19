//! Authorable node trees and a baked, parent-first simulation.
//! Scene IDs remain stable through edits and saves. Runtime slots are private.

use glam::{EulerRot, Mat4, Quat, Vec3 as V};
use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type Id = u64;
pub type Vec3 = [f32; 3];
pub type Result<T> = std::result::Result<T, String>;
pub const DT: f32 = 1.0 / 60.0;
/// Built-in node tags. A custom single-token tag also round-trips.
pub const KINDS: &[&str] = &[
    "Group",
    "Cube",
    "Sphere",
    "Cone",
    "Cylinder",
    "Roof",
    "Water",
    "Goal",
    "Pickup",
    "Spawn",
    "PointLight",
    "RigidBody",
];
pub const NODE_KINDS: &[&str] = KINDS;
pub const MAX_MESH_VERTICES: usize = 200_000;

fn check_vertex_count(count: usize) -> Result<()> {
    if count == 0 || count > MAX_MESH_VERTICES || count % 3 != 0 {
        return Err("Mesh must contain complete triangles and 1–200,000 vertices".into());
    }
    Ok(())
}

fn validate_mesh(mesh: &[[f32; 6]]) -> Result<()> {
    check_vertex_count(mesh.len())?;
    for v in mesh {
        if !v.iter().all(|c| c.is_finite()) {
            return Err("Non-finite mesh coordinate".into());
        }
        if v[..3].iter().any(|c| c.abs() > 0.51) {
            return Err("Mesh positions must fit the local unit box".into());
        }
        if v[3..].iter().all(|&c| c == 0.) {
            return Err("Mesh normal cannot be zero".into());
        }
    }
    Ok(())
}

fn write_mesh(out: &mut String, mesh: &[[f32; 6]]) {
    // Fixed-width IEEE-754 bits preserve exact normals across save and export.
    const HEX: &[u8] = b"0123456789abcdef";
    out.reserve(mesh.len() * 48);
    for coordinate in mesh.iter().flatten() {
        for byte in coordinate.to_be_bytes() {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 15) as usize] as char);
        }
    }
}

fn read_mesh(hex: &str) -> Result<Arc<[[f32; 6]]>> {
    // Check the size before allocation. Work on bytes to reject malformed
    // non-ASCII text without indexing through a Unicode character.
    if hex.len() % 48 != 0 {
        return Err("Incomplete mesh vertex".into());
    }
    let count = hex.len() / 48;
    check_vertex_count(count)?;
    let mut vertices = Vec::with_capacity(count);
    for group in hex.as_bytes().chunks_exact(48) {
        let mut vertex = [0.; 6];
        for (coordinate, digits) in vertex.iter_mut().zip(group.chunks_exact(8)) {
            let mut bits = 0u32;
            for &digit in digits {
                let value = (digit as char)
                    .to_digit(16)
                    .ok_or("Invalid mesh hex digit")?;
                bits = (bits << 4) | value;
            }
            *coordinate = f32::from_bits(bits);
        }
        vertices.push(vertex);
    }
    Ok(vertices.into())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub parent: Id,
    pub position: Vec3,
    pub velocity: Vec3,
    /// Intrinsic Euler XYZ, in degrees.
    pub rotation: Vec3,
    pub scale: Vec3,
    pub kind: String,
    /// Display RGB, each component in [0,1].
    pub color: Vec3,
    /// Surface controls in [0,1]. Legacy scenes use a rough dielectric.
    pub metallic: f32,
    pub roughness: f32,
    pub solid: bool,
    /// Optional de-indexed triangles, each vertex [x, y, z, nx, ny, nz].
    /// Editor history, duplicated nodes and play snapshots share this data.
    pub mesh: Option<Arc<[[f32; 6]]>>,
    /// Shared 256-square RGBA albedo used for object-local box mapping.
    pub texture: Option<Arc<[u8]>>,
    pub tiling: f32,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            name: "Cube".into(),
            parent: 0,
            position: [0.; 3],
            velocity: [0.; 3],
            rotation: [0.; 3],
            scale: [1.; 3],
            kind: "Cube".into(),
            color: [0.68, 0.75, 0.84],
            metallic: 0.,
            roughness: 0.75,
            solid: false,
            mesh: None,
            texture: None,
            tiling: 1.0,
        }
    }
}

impl Node {
    pub fn local_matrix(&self) -> Mat4 {
        let [x, y, z] = self.rotation.map(f32::to_radians);
        Mat4::from_scale_rotation_translation(
            self.scale.into(),
            Quat::from_euler(EulerRot::XYZ, x, y, z),
            self.position.into(),
        )
    }

    fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() || self.name.contains(['\r', '\n', '\0']) {
            return Err("Invalid node name".into());
        }
        if self.kind.is_empty()
            || self
                .kind
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err("Node kind must be one word".into());
        }
        for v in [self.position, self.velocity, self.rotation, self.scale] {
            if !V::from(v).is_finite() {
                return Err("Non-finite transform or velocity".into());
            }
        }
        if self
            .texture
            .as_ref()
            .is_some_and(|t| t.len() != 256 * 256 * 4)
            || !(0.05..=100.).contains(&self.tiling)
        {
            return Err("Invalid texture data or tiling".into());
        }
        if self.scale.contains(&0.) {
            return Err("Scale must be nonzero".into());
        }
        if !self.color.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err("RGB must be in 0..1".into());
        }
        if !(0.0..=1.0).contains(&self.metallic) || !(0.0..=1.0).contains(&self.roughness) {
            return Err("Metallic and roughness must be in 0..1".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    next: Id,
    nodes: BTreeMap<Id, Node>,
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            next: 1,
            nodes: BTreeMap::new(),
        }
    }
}

impl Scene {
    pub fn get(&self, id: Id) -> Result<&Node> {
        self.nodes
            .get(&id)
            .ok_or_else(|| format!("Unknown node {id}"))
    }
    /// Use reparent for structural edits. Validate untrusted edits before saving.
    pub fn get_mut(&mut self, id: Id) -> Result<&mut Node> {
        self.nodes
            .get_mut(&id)
            .ok_or_else(|| format!("Unknown node {id}"))
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (Id, &Node)> + ExactSizeIterator {
        self.nodes.iter().map(|(&id, n)| (id, n))
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn insert(&mut self, parent: Id, name: &str) -> Result<Id> {
        if parent != 0 {
            self.get(parent)?;
        }
        if name.contains(['\r', '\n']) {
            return Err("Invalid name".into());
        }
        let node = Node {
            parent,
            name: name.trim().into(),
            ..Node::default()
        };
        node.validate()?;
        let id = self.next;
        self.next = id.checked_add(1).ok_or("No IDs left")?;
        self.nodes.insert(id, node);
        Ok(id)
    }
    pub fn set(&mut self, id: Id, velocity: bool, v: Vec3) -> Result<()> {
        if !V::from(v).is_finite() {
            return Err("Expected finite coordinates".into());
        }
        let n = self.get_mut(id)?;
        if velocity {
            n.velocity = v
        } else {
            n.position = v
        }
        Ok(())
    }
    /// Keeps local coordinates. Rejects cycles even after direct edits.
    pub fn reparent(&mut self, id: Id, parent: Id) -> Result<()> {
        self.get(id)?;
        let mut p = parent;
        let mut remaining = self.len();
        while p != 0 {
            if p == id || remaining == 0 {
                return Err("Cannot create a cycle".into());
            }
            remaining -= 1;
            p = self.get(p)?.parent;
        }
        self.get_mut(id)?.parent = parent;
        Ok(())
    }
    pub fn remove_leaf(&mut self, id: Id) -> Result<()> {
        if self.nodes.values().any(|n| n.parent == id) {
            return Err("Move or remove children first".into());
        }
        self.nodes.remove(&id).ok_or("Unknown node")?;
        Ok(())
    }
    pub fn remove_subtree(&mut self, id: Id) -> Result<usize> {
        let ids = self.subtree(id)?;
        for key in &ids {
            self.nodes.remove(key);
        }
        Ok(ids.len())
    }
    pub fn duplicate_subtree(&mut self, id: Id) -> Result<Id> {
        self.duplicate_with_ids(id).map(|p| p.0)
    }
    pub fn duplicate_with_ids(&mut self, id: Id) -> Result<(Id, HashMap<Id, Id>)> {
        let ids = self.subtree(id)?;
        let first = self.next;
        self.next = self
            .next
            .checked_add(ids.len() as Id)
            .ok_or("No IDs left")?;
        let mut copies = HashMap::new();
        for (offset, old) in ids.into_iter().enumerate() {
            let mut n = self.nodes[&old].clone();
            if old == id {
                n.name.push_str(" copy");
            } else {
                n.parent = copies[&n.parent];
            }
            let new = first + offset as Id;
            self.nodes.insert(new, n);
            copies.insert(old, new);
        }
        Ok((first, copies))
    }
    fn subtree(&self, id: Id) -> Result<Vec<Id>> {
        self.get(id)?;
        let mut selected = Vec::new();
        let mut root_depth = None;
        self.traverse(|key, _, _, depth, _, _| {
            if key == id {
                root_depth = Some(depth)
            } else if root_depth.is_some_and(|d| depth <= d) {
                root_depth = None
            }
            if root_depth.is_some() {
                selected.push(key)
            }
        })?;
        Ok(selected)
    }

    // Explicit stack so a deep imported hierarchy cannot exhaust the call stack.
    // The callback receives stable ID, node, parent slot, depth, local, world.
    fn traverse(
        &self,
        mut visit: impl FnMut(Id, &Node, Option<usize>, usize, Mat4, Mat4),
    ) -> Result<()> {
        let distinct: HashSet<_> = self
            .nodes
            .values()
            .filter_map(|n| n.texture.as_ref().map(|t| t.as_ptr()))
            .collect();
        if distinct.len() > 24 {
            return Err("A scene can use up to 24 distinct texture maps".into());
        }
        let mut children = HashMap::<Id, Vec<Id>>::new();
        for (id, n) in self.iter() {
            children.entry(n.parent).or_default().push(id);
        }
        let mut stack = Vec::new();
        let mut visited = 0;
        let mut checked_meshes = HashSet::new();
        if let Some(roots) = children.get(&0) {
            for &id in roots.iter().rev() {
                stack.push((id, None, 0, Mat4::IDENTITY));
            }
        }
        while let Some((id, parent, depth, base)) = stack.pop() {
            let n = &self.nodes[&id];
            n.validate().map_err(|e| format!("Node {id}: {e}"))?;
            if let Some(mesh) = &n.mesh {
                if checked_meshes.insert((mesh.as_ptr(), mesh.len())) {
                    validate_mesh(mesh).map_err(|e| format!("Node {id}: {e}"))?;
                }
            }
            let local = n.local_matrix();
            let world = base * local;
            if !world.is_finite() {
                return Err(format!("Node {id}: transform overflow"));
            }
            visit(id, n, parent, depth, local, world);
            if let Some(kids) = children.get(&id) {
                for &kid in kids.iter().rev() {
                    stack.push((kid, Some(visited), depth + 1, world));
                }
            }
            visited += 1;
        }
        if visited != self.len() {
            return Err("Invalid parent or cycle".into());
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        self.traverse(|_, _, _, _, _, _| {})
    }
    pub fn world_matrices(&self) -> Result<Vec<(Id, Mat4)>> {
        let mut result = Vec::with_capacity(self.len());
        self.traverse(|id, _, _, _, _, m| result.push((id, m)))?;
        Ok(result)
    }
    pub fn bake(&self) -> Result<Runtime> {
        let mut r = Runtime::default();
        let mut movers = Table::<Velocity>::default();
        let mut ancestors = Vec::<usize>::new();
        self.traverse(|id, n, parent, depth, local, world| {
            let slot = r.ids.len();
            while ancestors.len() > depth {
                r.ends[ancestors.pop().unwrap()] = slot;
            }
            ancestors.push(slot);
            r.slots.insert(id, slot);
            r.ids.push(id);
            r.parents.push(parent);
            r.depth.push(depth);
            r.ends.push(self.len());
            r.local.push(local);
            r.world.push(world);
            r.changed.push(slot);
            if n.velocity != [0.; 3] {
                movers.insert(id, slot, Velocity(n.velocity));
            }
        })?;
        r.dirty.reserve(movers.rows.len());
        r.tables.insert(TypeId::of::<Velocity>(), Box::new(movers));
        Ok(r)
    }

    /// v3 stores metallic and roughness after RGB. Only scenes with geometry
    /// need v4. Its extra field is hex vertex data, @id for shared geometry,
    /// or a dash for nodes with no embedded mesh. Keep the name last.
    pub fn encode(&self) -> String {
        let textured = self
            .nodes
            .values()
            .any(|n| n.texture.is_some() || n.tiling != 1.);
        let mut texowners = HashMap::new();
        let meshes = textured || self.nodes.values().any(|n| n.mesh.is_some());
        let version = if textured {
            5
        } else if meshes {
            4
        } else {
            3
        };
        let mut owners = HashMap::new();
        let mut out = format!("scene-v{version} {}\n", self.next);
        for (id, n) in self.iter() {
            let [x, y, z] = n.position;
            let [a, b, c] = n.velocity;
            let [rx, ry, rz] = n.rotation;
            let [sx, sy, sz] = n.scale;
            let [r, g, blue] = n.color;
            write!(out,"{id} {} {x} {y} {z} {a} {b} {c} {rx} {ry} {rz} {sx} {sy} {sz} {r} {g} {blue} {} {} ",
                n.parent,n.metallic,n.roughness).unwrap();
            if meshes {
                if let Some(mesh) = &n.mesh {
                    let key = (mesh.as_ptr(), mesh.len());
                    if let Some(owner) = owners.get(&key) {
                        write!(out, "@{owner}").unwrap();
                    } else {
                        owners.insert(key, id);
                        write_mesh(&mut out, mesh);
                    }
                } else {
                    out.push('-');
                }
                out.push(' ');
            }
            if textured {
                write!(out, "{} ", n.tiling).unwrap();
                match &n.texture {
                    None => out.push('-'),
                    Some(bytes) => {
                        if let Some(owner) = texowners.get(&bytes.as_ptr()) {
                            write!(out, "@{owner}").unwrap()
                        } else {
                            texowners.insert(bytes.as_ptr(), id);
                            const HEX: &[u8] = b"0123456789abcdef";
                            for &b in bytes.iter() {
                                out.push(HEX[(b >> 4) as usize] as char);
                                out.push(HEX[(b & 15) as usize] as char);
                            }
                        }
                    }
                }
                out.push(' ');
            }
            writeln!(out, "{} {} {}", u8::from(n.solid), n.kind, n.name).unwrap();
        }
        out
    }
    pub fn try_encode(&self) -> Result<String> {
        self.validate()?;
        Ok(self.encode())
    }
    pub fn decode(s: &str) -> Result<Self> {
        let mut lines = s.trim_start_matches('\u{feff}').lines();
        let (version, num) = lines
            .next()
            .and_then(|l| l.split_once(' '))
            .ok_or("Invalid scene header")?;
        let fields = match version {
            "scene-v1" => 9,
            "scene-v2" => 20,
            "scene-v3" => 22,
            "scene-v4" => 23,
            "scene-v5" => 25,
            _ => return Err("Unsupported scene format".into()),
        };
        let next = num
            .parse::<Id>()
            .ok()
            .filter(|&v| v > 0)
            .ok_or("Invalid scene header")?;
        let mut scene = Scene {
            next,
            nodes: BTreeMap::new(),
        };
        for (index, line) in lines.enumerate() {
            let parts: Vec<_> = line.splitn(fields, ' ').collect();
            if parts.len() != fields {
                return Err(format!("Invalid node at line {}", index + 2));
            }
            let id = parts[0].parse::<Id>().map_err(|_| "Bad ID")?;
            if id == 0 || id >= next || scene.nodes.contains_key(&id) {
                return Err("Duplicate or out-of-range ID".into());
            }
            let vector = |offset: usize| -> Result<Vec3> {
                let mut v = [0.; 3];
                for (i, x) in v.iter_mut().enumerate() {
                    *x = parts[offset + i]
                        .parse()
                        .map_err(|_| format!("Bad number at node {id}"))?;
                }
                Ok(v)
            };
            let mut n = Node {
                parent: parts[1].parse().map_err(|_| "Bad parent")?,
                position: vector(2)?,
                velocity: vector(5)?,
                name: parts[fields - 1].into(),
                ..Node::default()
            };
            if fields >= 20 {
                n.rotation = vector(8)?;
                n.scale = vector(11)?;
                n.color = vector(14)?;
                if fields >= 22 {
                    n.metallic = parts[17].parse().map_err(|_| "Bad metallic value")?;
                    n.roughness = parts[18].parse().map_err(|_| "Bad roughness value")?;
                }
                if fields == 25 {
                    n.tiling = parts[20].parse().map_err(|_| "Bad tiling")?;
                    let data = parts[21];
                    if data != "-" {
                        n.texture = Some(if let Some(owner) = data.strip_prefix('@') {
                            scene
                                .get(owner.parse().map_err(|_| "Bad texture ID")?)?
                                .texture
                                .clone()
                                .ok_or("Missing texture")?
                        } else {
                            if data.len() != 256 * 256 * 8 || !data.is_ascii() {
                                return Err("Invalid texture size".into());
                            }
                            let bytes = (0..data.len())
                                .step_by(2)
                                .map(|i| {
                                    u8::from_str_radix(&data[i..i + 2], 16)
                                        .map_err(|_| "Bad texture byte".to_string())
                                })
                                .collect::<Result<Vec<_>>>()?;
                            bytes.into()
                        });
                    }
                }
                if fields >= 23 && parts[19] != "-" {
                    n.mesh = Some(if let Some(reference) = parts[19].strip_prefix('@') {
                        let owner = reference.parse::<Id>().map_err(|_| "Bad mesh reference")?;
                        scene
                            .get(owner)?
                            .mesh
                            .clone()
                            .ok_or("Missing shared mesh")?
                    } else {
                        read_mesh(parts[19])?
                    });
                }
                n.solid = match parts[fields - 3] {
                    "1" => true,
                    "0" => false,
                    _ => return Err("Bad solid flag".into()),
                };
                n.kind = parts[fields - 2].into();
            }
            scene.nodes.insert(id, n);
        }
        scene.validate()?;
        Ok(scene)
    }
}

/// Register any owned, cloneable data as a transient gameplay component.
/// Components belong to a play session. Only authored fields are serialized.
pub trait Component: Clone + std::fmt::Debug + Send + Sync + 'static {}
impl<T: Clone + std::fmt::Debug + Send + Sync + 'static> Component for T {}

/// Local units per second. Loaded from nonzero Node velocities when baking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Velocity(pub Vec3);

#[derive(Clone, Debug)]
struct Entry<T> {
    id: Id,
    slot: usize,
    value: T,
}

// One packed table per component type. Detaching swaps the last row into
// the gap; the vector retains storage for later additions.
#[derive(Clone, Debug)]
struct Table<T> {
    rows: Vec<Entry<T>>,
    indices: HashMap<Id, usize>,
}
impl<T> Default for Table<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            indices: HashMap::new(),
        }
    }
}
impl<T> Table<T> {
    fn insert(&mut self, id: Id, slot: usize, value: T) -> Option<T> {
        if let Some(&idx) = self.indices.get(&id) {
            return Some(std::mem::replace(&mut self.rows[idx].value, value));
        }
        self.indices.insert(id, self.rows.len());
        self.rows.push(Entry { id, slot, value });
        None
    }
    fn remove(&mut self, id: Id) -> Option<T> {
        let idx = self.indices.remove(&id)?;
        let row = self.rows.swap_remove(idx);
        if let Some(moved) = self.rows.get(idx) {
            self.indices.insert(moved.id, idx);
        }
        Some(row.value)
    }
}

// The dynamic lookup happens once per system, outside the per-entity loop.
trait ErasedTable: Any + std::fmt::Debug + Send + Sync {
    fn cloned(&self) -> Box<dyn ErasedTable>;
    fn any(&self) -> &dyn Any;
    fn any_mut(&mut self) -> &mut dyn Any;
}
impl<T: Component> ErasedTable for Table<T> {
    fn cloned(&self) -> Box<dyn ErasedTable> {
        Box::new(self.clone())
    }
    fn any(&self) -> &dyn Any {
        self
    }
    fn any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
impl Clone for Box<dyn ErasedTable> {
    fn clone(&self) -> Self {
        self.cloned()
    }
}

/// Packed, independent play snapshot. A subtree occupies the contiguous range
/// from its root slot up to (but excluding) ends[root].
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    ids: Vec<Id>,
    slots: HashMap<Id, usize>,
    depth: Vec<usize>,
    parents: Vec<Option<usize>>,
    ends: Vec<usize>,
    local: Vec<Mat4>,
    world: Vec<Mat4>,
    tables: HashMap<TypeId, Box<dyn ErasedTable>>,
    dirty: Vec<usize>,
    changed: Vec<usize>,
}
#[derive(Clone, Copy, Debug)]
pub struct TickStats {
    pub elapsed: Duration,
    pub movers: usize,
    pub transforms_updated: usize,
}
impl Runtime {
    fn table<T: Component>(&self) -> Option<&Table<T>> {
        self.tables.get(&TypeId::of::<T>())?.any().downcast_ref()
    }
    fn table_mut<T: Component>(&mut self) -> Option<&mut Table<T>> {
        self.tables
            .get_mut(&TypeId::of::<T>())?
            .any_mut()
            .downcast_mut()
    }
    pub fn register<T: Component>(&mut self) {
        self.tables
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Table::<T>::default()));
    }
    pub fn attach<T: Component>(&mut self, id: Id, value: T) -> Result<Option<T>> {
        let slot = *self.slots.get(&id).ok_or("Unknown node")?;
        self.register::<T>();
        Ok(self.table_mut::<T>().unwrap().insert(id, slot, value))
    }
    pub fn detach<T: Component>(&mut self, id: Id) -> Option<T> {
        self.table_mut::<T>()?.remove(id)
    }
    pub fn component<T: Component>(&self, id: Id) -> Option<&T> {
        let table = self.table::<T>()?;
        Some(&table.rows[*table.indices.get(&id)?].value)
    }
    pub fn component_mut<T: Component>(&mut self, id: Id) -> Option<&mut T> {
        let table = self.table_mut::<T>()?;
        Some(&mut table.rows[*table.indices.get(&id)?].value)
    }
    pub fn query<T: Component>(&self) -> impl Iterator<Item = (Id, &T)> + '_ {
        self.table::<T>()
            .into_iter()
            .flat_map(|table| table.rows.iter().map(|row| (row.id, &row.value)))
    }

    /// Process independent components, then join before the next system.
    /// Zero or one worker uses the calling thread. Keep small jobs local.
    pub fn run_system<T: Component>(&mut self, workers: usize, update: impl Fn(Id, &mut T) + Sync) {
        let Some(table) = self.table_mut::<T>() else {
            return;
        };
        let rows = &mut table.rows;
        let apply = |part: &mut [Entry<T>]| {
            for row in part {
                update(row.id, &mut row.value);
            }
        };
        if workers <= 1 || rows.len() < 512 {
            return apply(rows);
        }
        let workers = workers.min(std::thread::available_parallelism().map_or(1, usize::from));
        let size = rows.len().div_ceil(workers).max(256);
        std::thread::scope(|scope| {
            let mut batches = rows.chunks_mut(size);
            let local = batches.next().unwrap();
            for batch in batches {
                scope.spawn(|| apply(batch));
            }
            apply(local);
        });
    }

    pub fn world(&self, id: Id) -> Option<Mat4> {
        self.slots.get(&id).map(|&i| self.world[i])
    }
    pub fn local(&self, id: Id) -> Option<Vec3> {
        self.slots
            .get(&id)
            .map(|&i| self.local[i].w_axis.truncate().to_array())
    }
    /// Queue a complete local transform for play-mode edits. Call sync after a batch.
    pub fn set_local_matrix(&mut self, id: Id, matrix: Mat4) -> Result<()> {
        if !matrix.is_finite() {
            return Err("Expected a finite local transform".into());
        }
        let i = *self.slots.get(&id).ok_or("Unknown node")?;
        if self.local[i] != matrix {
            self.local[i] = matrix;
            self.dirty.push(i);
        }
        Ok(())
    }
    /// Queue a local translation. Call sync or tick before reading world matrices.
    pub fn set_position(&mut self, id: Id, v: Vec3) -> Result<()> {
        if !V::from(v).is_finite() {
            return Err("Expected finite coordinates".into());
        }
        let i = *self.slots.get(&id).ok_or("Unknown node")?;
        let pos = V::from(v).extend(1.);
        if self.local[i].w_axis != pos {
            self.local[i].w_axis = pos;
            self.dirty.push(i);
        }
        Ok(())
    }
    pub fn sync(&mut self) {
        self.changed.clear();
        // Sort only manually edited or moving roots, never the whole hierarchy.
        self.dirty.sort_unstable();
        let mut done = 0;
        for &root in &self.dirty {
            if root < done {
                continue;
            }
            done = self.ends[root];
            for i in root..done {
                self.world[i] = match self.parents[i] {
                    Some(p) => self.world[p] * self.local[i],
                    None => self.local[i],
                };
                self.changed.push(i);
            }
        }
        self.dirty.clear();
    }
    pub fn tick(&mut self) {
        if let Some(movers) = self.tables.get(&TypeId::of::<Velocity>()) {
            let velocities = movers.any().downcast_ref::<Table<Velocity>>().unwrap();
            for row in &velocities.rows {
                let delta = V::from(row.value.0) * DT;
                self.local[row.slot].w_axis += delta.extend(0.);
                self.dirty.push(row.slot);
            }
        }
        self.sync()
    }
    pub fn profiled_tick(&mut self) -> TickStats {
        let start = Instant::now();
        self.tick();
        TickStats {
            elapsed: start.elapsed(),
            movers: self.table::<Velocity>().map_or(0, |t| t.rows.len()),
            transforms_updated: self.changed.len(),
        }
    }
    pub fn matrices(&self) -> impl Iterator<Item = (Id, Mat4)> + '_ {
        self.ids.iter().copied().zip(self.world.iter().copied())
    }
    pub fn changed_matrices(&self) -> impl Iterator<Item = (Id, Mat4)> + '_ {
        self.changed.iter().map(|&i| (self.ids[i], self.world[i]))
    }
    pub fn rows(&self) -> impl Iterator<Item = (Id, usize, Vec3)> + '_ {
        self.ids.iter().enumerate().map(|(i, &id)| {
            (
                id,
                self.depth[i],
                self.world[i].w_axis.truncate().to_array(),
            )
        })
    }
}
