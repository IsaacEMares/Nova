use crate::mesh::{self, Batch, Instance};
use eframe::{egui, egui_wgpu::RenderState};
use glam::{Mat4, Vec3};
use wgpu::{util::DeviceExt, *};

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
fn texture(d: &Device, wh: [u32; 2], fmt: TextureFormat, count: u32) -> TextureView {
    d.create_texture(&TextureDescriptor {
        label: Some("Scene target"),
        size: Extent3d {
            width: wh[0],
            height: wh[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: count,
        dimension: TextureDimension::D2,
        format: fmt,
        usage: TextureUsages::RENDER_ATTACHMENT
            | if count == 1 {
                TextureUsages::TEXTURE_BINDING
            } else {
                TextureUsages::empty()
            },
        view_formats: &[],
    })
    .create_view(&Default::default())
}
struct Target {
    wh: [u32; 2],
    color: TextureView,
    ms: Option<TextureView>,
    depth: TextureView,
    id: egui::TextureId,
}
struct Geometry {
    vertices: Buffer,
    count: u32,
    instances: Buffer,
}
pub struct Renderer {
    rs: RenderState,
    target: Option<Target>,
    uniform: Buffer,
    frame: BindGroup,
    shadows: BindGroup,
    albedo: Texture,
    uploaded: Vec<std::sync::Arc<[u8]>>,
    shadow_view: TextureView,
    pipelines: [RenderPipeline; 3],
    shapes: Vec<Geometry>,
    models: std::collections::HashMap<usize, (mesh::Model, Geometry)>,
    pub adapter: String,
    pub samples: u32,
}
fn buffer(d: &Device, size: u64) -> Buffer {
    d.create_buffer(&BufferDescriptor {
        label: None,
        size,
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
impl Renderer {
    pub fn new(rs: &RenderState) -> Self {
        let d = &rs.device;
        let adapter = format!("{:?}", rs.adapter.get_info().backend);
        let samples = if [FORMAT, DEPTH].iter().all(|f| {
            rs.adapter
                .get_texture_format_features(*f)
                .flags
                .sample_count_supported(4)
        }) {
            4
        } else {
            1
        };
        let uniform = d.create_buffer(&BufferDescriptor {
            label: Some("Camera and sun"),
            size: 512,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_view = texture(d, [2048; 2], DEPTH, 1);
        let sampler = d.create_sampler(&SamplerDescriptor {
            compare: Some(CompareFunction::LessEqual),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let layout = |ty: &[BindingType]| {
            d.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: None,
                entries: &ty
                    .iter()
                    .enumerate()
                    .map(|(i, t)| BindGroupLayoutEntry {
                        binding: i as _,
                        visibility: ShaderStages::VERTEX_FRAGMENT,
                        ty: *t,
                        count: None,
                    })
                    .collect::<Vec<_>>(),
            })
        };
        let camera = layout(&[BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        }]);
        let lights = layout(&[
            BindingType::Texture {
                sample_type: TextureSampleType::Depth,
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
            BindingType::Sampler(SamplerBindingType::Comparison),
            BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension: TextureViewDimension::D2Array,
                multisampled: false,
            },
            BindingType::Sampler(SamplerBindingType::Filtering),
        ]);
        let frame = d.create_bind_group(&BindGroupDescriptor {
            layout: &camera,
            label: None,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let albedo = d.create_texture(&TextureDescriptor {
            label: Some("Scene materials"),
            size: Extent3d {
                width: 256,
                height: 256,
                depth_or_array_layers: 24,
            },
            mip_level_count: 9,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let maps = albedo.create_view(&Default::default());
        let linear = d.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            ..Default::default()
        });
        let shadows = d.create_bind_group(&BindGroupDescriptor {
            layout: &lights,
            label: None,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&shadow_view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&sampler),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(&maps),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Sampler(&linear),
                },
            ],
        });
        let shader = d.create_shader_module(include_wgsl!("scene.wgsl"));
        let shapes = (0..8)
            .map(|k| {
                let v = mesh::mesh(k);
                Geometry {
                    vertices: d.create_buffer_init(&util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::cast_slice(&v),
                        usage: BufferUsages::VERTEX,
                    }),
                    count: v.len() as u32,
                    instances: buffer(d, 8192),
                }
            })
            .collect();
        let pipelines = std::array::from_fn(|index| {
            let shadow = index == 0;
            let sky = index == 1;
            let layers = [&camera, &lights];
            let targets = [Some(FORMAT.into())];
            let pipeline_layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: if shadow { &layers[..1] } else { &layers },
                push_constant_ranges: &[],
            });
            let layouts = [
                VertexBufferLayout {
                    array_stride: 24,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3],
                },
                VertexBufferLayout {
                    array_stride: 96,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![2=>Float32x4,3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Float32x4,7=>Float32x4],
                },
            ];
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some(["shadow", "sky_vs", "vs"][index]),
                    compilation_options: Default::default(),
                    buffers: if sky { &[] } else { &layouts },
                },
                fragment: if shadow {
                    None
                } else {
                    Some(FragmentState {
                        module: &shader,
                        entry_point: Some(if sky { "sky_fs" } else { "fs" }),
                        compilation_options: Default::default(),
                        targets: &targets,
                    })
                },
                primitive: Default::default(),
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: !sky,
                    depth_compare: CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: if shadow {
                        DepthBiasState {
                            constant: 2,
                            slope_scale: 1.3,
                            clamp: 0.,
                        }
                    } else {
                        Default::default()
                    },
                }),
                multisample: MultisampleState {
                    count: if shadow { 1 } else { samples },
                    ..Default::default()
                },
                multiview: None,
                cache: None,
            })
        });
        Self {
            rs: rs.clone(),
            target: None,
            uniform,
            frame,
            shadows,
            albedo,
            uploaded: Vec::new(),
            shadow_view,
            pipelines,
            shapes,
            models: Default::default(),
            adapter,
            samples,
        }
    }
    pub fn render(
        &mut self,
        wh: [u32; 2],
        batch: &Batch,
        vp: Mat4,
        eye: Vec3,
        t: f32,
    ) -> egui::TextureId {
        let rs = &self.rs;
        let (d, q) = (&rs.device, &rs.queue);
        if self.target.as_ref().map(|t| t.wh) != Some(wh) {
            let color = texture(d, wh, FORMAT, 1);
            let mut renderer = rs.renderer.write();
            let id = if let Some(t) = self.target.take() {
                renderer.update_egui_texture_from_wgpu_texture(d, &color, FilterMode::Linear, t.id);
                t.id
            } else {
                renderer.register_native_texture(d, &color, FilterMode::Linear)
            };
            self.target = Some(Target {
                wh,
                color,
                ms: (self.samples > 1).then(|| texture(d, wh, FORMAT, self.samples)),
                depth: texture(d, wh, DEPTH, self.samples),
                id,
            });
        }
        for (layer, tex) in batch.textures.iter().enumerate() {
            if self
                .uploaded
                .get(layer)
                .is_some_and(|t| std::sync::Arc::ptr_eq(t, tex))
            {
                continue;
            }
            let mut mip = image::RgbaImage::from_raw(256, 256, tex.to_vec()).unwrap();
            for level in 0..9 {
                let size = 256 >> level;
                q.write_texture(
                    TexelCopyTextureInfo {
                        texture: &self.albedo,
                        mip_level: level,
                        origin: Origin3d {
                            x: 0,
                            y: 0,
                            z: layer as u32,
                        },
                        aspect: TextureAspect::All,
                    },
                    mip.as_raw(),
                    TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * size),
                        rows_per_image: Some(size),
                    },
                    Extent3d {
                        width: size,
                        height: size,
                        depth_or_array_layers: 1,
                    },
                );
                if size > 1 {
                    mip = image::imageops::resize(
                        &mip,
                        size / 2,
                        size / 2,
                        image::imageops::FilterType::Triangle,
                    );
                }
            }
        }
        self.uploaded.clone_from(&batch.textures);
        let target = self.target.as_ref().unwrap();
        let sun = batch.sky.direction();
        let light = Mat4::orthographic_rh(-24., 24., -24., 24., 0.5, 130.)
            * Mat4::look_at_rh(sun * 59., Vec3::ZERO, Vec3::Y);
        let inv = vp.inverse();
        let axes = Mat4::from_cols(
            inv.x_axis,
            inv.y_axis,
            (inv.project_point3(Vec3::Z) - eye).extend(0.) * (inv.z_axis.w + inv.w_axis.w),
            Vec3::ZERO.extend(2. / wh[1] as f32),
        );
        let mut data = [0f32; 128];
        data[..16].copy_from_slice(&vp.to_cols_array());
        data[16..32].copy_from_slice(&light.to_cols_array());
        data[32..48].copy_from_slice(&axes.to_cols_array());
        data[48..52].copy_from_slice(&eye.extend(t).to_array());
        data[52..56].copy_from_slice(&sun.extend(2. / wh[0] as f32).to_array());
        data[56] = batch.lights.len() as f32;
        data[57] = batch.sky.fill;
        data[58] = batch.sky.range;
        data[59] = batch.sky.elevation;
        data[124..127].copy_from_slice(&batch.sky.color);
        data[127] = batch.sky.intensity;
        for (i, l) in batch.lights.iter().enumerate() {
            data[60 + i * 8..68 + i * 8].copy_from_slice(l);
        }
        q.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&data));
        for (g, set) in self.shapes.iter_mut().zip(&batch.sets) {
            if set.is_empty() {
                continue;
            }
            let bytes = bytemuck::cast_slice::<Instance, u8>(set);
            if bytes.len() as u64 > g.instances.size() {
                g.instances = buffer(d, bytes.len().next_power_of_two() as u64);
            }
            q.write_buffer(&g.instances, 0, bytes);
        }
        // Keep GPU buffers alive while an imported mesh is in the current batch.
        self.models.retain(|key, _| batch.models.contains_key(key));
        for (&key, (verts, instances)) in &batch.models {
            let (_, geo) = self.models.entry(key).or_insert_with(|| {
                (
                    verts.clone(),
                    Geometry {
                        vertices: d.create_buffer_init(&util::BufferInitDescriptor {
                            label: Some("Model"),
                            contents: bytemuck::cast_slice(verts.as_ref()),
                            usage: BufferUsages::VERTEX,
                        }),
                        count: verts.len() as u32,
                        instances: buffer(d, 1024),
                    },
                )
            });
            let bytes = bytemuck::cast_slice::<Instance, u8>(instances);
            if bytes.len() as u64 > geo.instances.size() {
                geo.instances = buffer(d, bytes.len().next_power_of_two() as u64)
            }
            q.write_buffer(&geo.instances, 0, bytes);
        }
        let mut enc = d.create_command_encoder(&Default::default());
        for shadow in [true, false] {
            let colors = [Some(RenderPassColorAttachment {
                view: target.ms.as_ref().unwrap_or(&target.color),
                resolve_target: target.ms.as_ref().map(|_| &target.color),
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    // Only the single-sample image is read by the editor.
                    store: if target.ms.is_some() {
                        StoreOp::Discard
                    } else {
                        StoreOp::Store
                    },
                },
            })];
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: None,
                color_attachments: if shadow { &[] } else { &colors },
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: if shadow {
                        &self.shadow_view
                    } else {
                        &target.depth
                    },
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: if shadow {
                            StoreOp::Store
                        } else {
                            StoreOp::Discard
                        },
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.frame, &[]);
            if !shadow {
                pass.set_bind_group(1, &self.shadows, &[]);
            }
            pass.set_pipeline(&self.pipelines[if shadow { 0 } else { 2 }]);
            for (k, (g, set)) in self.shapes.iter().zip(&batch.sets).enumerate() {
                if !set.is_empty() {
                    pass.set_vertex_buffer(0, g.vertices.slice(..));
                    pass.set_vertex_buffer(1, g.instances.slice(..));
                    pass.draw(
                        0..g.count,
                        0..if shadow {
                            set.len() as u32
                        } else {
                            batch.counts[k]
                        },
                    );
                }
            }
            for (key, (_, geo)) in &self.models {
                pass.set_vertex_buffer(0, geo.vertices.slice(..));
                pass.set_vertex_buffer(1, geo.instances.slice(..));
                pass.draw(0..geo.count, 0..batch.models[key].1.len() as u32);
            }
            if !shadow {
                // Draw at the far plane so depth testing can skip covered sky.
                pass.set_pipeline(&self.pipelines[1]);
                pass.draw(0..3, 0..1);
            }
        }
        q.submit(Some(enc.finish()));
        target.id
    }
}
