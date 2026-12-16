//! Optical model based on archisvaze/liquid-glass webgl.html (see THIRD_PARTY_NOTICES.md).
//! Each inset contour has a constant signed distance. Its outward normals give
//! the analytic gradient of the rounded rectangle, including the corner arcs.
use eframe::egui::{self, Color32 as C, Mesh, Painter, Rect, TextureHandle, TextureId, Vec2, pos2};
use eframe::glow::{self, HasContext};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

// Independent textures avoid reallocating the player's framebuffer when a popup appears.
#[derive(Clone)]
pub struct FloatingGlass {
    texture: TextureHandle,
    allocated: Arc<AtomicU64>,
}
impl FloatingGlass {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            texture: ctx.load_texture(
                "floating-underlay",
                egui::ColorImage::filled([1, 1], C::TRANSPARENT),
                egui::TextureOptions::LINEAR,
            ),
            allocated: Arc::default(),
        }
    }
    pub fn paint(&self, p: &Painter, r: Rect) {
        let idx = std::array::from_fn(|_| p.add(egui::Shape::Noop));
        self.render(p, r, idx, 8, false);
    }
    fn render(
        &self,
        p: &Painter,
        r: Rect,
        idx: [egui::layers::ShapeIdx; 4],
        radius: u8,
        small: bool,
    ) {
        let bounds = r.intersect(p.ctx().content_rect());
        if bounds.size().min_elem() < 1. || !r.intersects(p.clip_rect()) {
            return;
        }
        let blur = if small { 10. } else { 16. };
        let id = self.texture.id();
        let allocated = self.allocated.clone();
        let capture = egui::PaintCallback {
            rect: bounds,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let Some(texture) = painter.texture(id) else {
                    return;
                };
                let v = info.viewport_in_pixels();
                if v.width_px <= 0 || v.height_px <= 0 {
                    return;
                }
                let size = ((v.width_px as u64) << 32) | v.height_px as u64;
                let gl = painter.gl();
                // SAFETY: egui_glow runs this callback with its own GL context current.
                // Source is the current framebuffer. No pixels leave the GPU.
                unsafe {
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                    // Restore level zero for the copy. Display a box-filtered mip
                    // so text beneath the player blends into broad patches of color.
                    let level = (blur * info.pixels_per_point).log2().round().clamp(3., 5.) as i32;
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_BASE_LEVEL, 0);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, level);
                    if allocated.load(Ordering::Relaxed) != size {
                        gl.copy_tex_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            glow::RGBA8,
                            v.left_px,
                            v.from_bottom_px,
                            v.width_px,
                            v.height_px,
                            0,
                        );
                        allocated.store(size, Ordering::Relaxed);
                    } else {
                        gl.copy_tex_sub_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            0,
                            0,
                            v.left_px,
                            v.from_bottom_px,
                            v.width_px,
                            v.height_px,
                        );
                    }
                    gl.generate_mipmap(glow::TEXTURE_2D);
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_BASE_LEVEL, level);
                    gl.bind_texture(glow::TEXTURE_2D, None);
                }
            })),
        };
        let source = Source {
            texture: id,
            bounds,
            uv: Rect::from_min_max(pos2(0., 1.), pos2(1., 0.)),
        };
        let lens = if small { Lens::ThinCard } else { Lens::Control };
        let tint = if small {
            C::from_rgba_unmultiplied(17, 21, 28, 178)
        } else {
            C::from_rgba_unmultiplied(12, 16, 23, 184)
        };
        let layers: [egui::Shape; 4] = [
            capture.into(),
            source.mesh(r, radius as f32, lens).into(),
            egui::Shape::rect_filled(r, radius, tint),
            egui::Shape::rect_stroke(
                r,
                radius,
                (1., C::from_white_alpha(42)),
                egui::StrokeKind::Inside,
            ),
        ];
        for (index, shape) in idx.into_iter().zip(layers) {
            p.set(index, shape);
        }
        crate::style::rim(p, r, radius);
    }
}
// Reserve the background before laying out variable-size popup contents.
pub fn popup(p: &Painter, key: egui::Id, radius: u8, content: impl FnOnce() -> Rect) {
    let idx = std::array::from_fn(|_| p.add(egui::Shape::Noop));
    let r = content();
    if !p.is_visible() || !r.intersects(p.clip_rect()) {
        return;
    }
    let ctx = p.ctx();
    let id = key.with("glass-underlay");
    let glass = ctx
        .data(|d| d.get_temp::<FloatingGlass>(id))
        .unwrap_or_else(|| {
            let glass = FloatingGlass::new(ctx);
            ctx.data_mut(|d| d.insert_temp(id, glass.clone()));
            glass
        });
    glass.render(p, r, idx, radius, true);
}
#[derive(Clone, Copy)]
pub struct Source {
    pub texture: TextureId,
    pub bounds: Rect,
    pub uv: Rect,
}

#[derive(Clone, Copy, PartialEq)]
enum Lens {
    Control,
    ThinCard,
}

pub fn backdrop(ctx: &egui::Context) -> TextureHandle {
    // Keep the folds in logical coordinates so resizing doesn't move them off the controls.
    let mut image = egui::ColorImage::filled([1024, 768], C::from_gray(12));
    for x in 0..1024 {
        let u = x as f32 / 1024.;
        let waves = [
            (70. + 46. * (u * 9. - 2.).sin() + 13. * (u * 19.).cos(), 1.),
            (
                136. + 26. * (u * 12. + 1.).sin() + 14. * (u * 23.).cos(),
                0.75,
            ),
            (
                80. + 17. * (u * 23. + 0.6).sin() + 6. * (u * 38.).cos(),
                0.95,
            ),
        ];
        for y in 0..768 {
            let v = y as f32;
            let mut light = 0.;
            if y < 225 {
                for (line, strength) in waves {
                    let d = v - line;
                    light += (if y < 210 { 1. } else { (225 - y) as f32 / 15. })
                        * strength
                        * (64. * (-d.abs() / 1.35).exp()
                            + 29. * (-d.abs() / if d > 0. { 5. } else { 24. }).exp());
                }
            }
            let d = (v + u * 270. + 25. * (u * 13.).sin()).rem_euclid(91.) - 45.5;
            light += (if y < 210 { 10. } else { 6. })
                * (-d.abs() / 9.).exp()
                * ((767 - y) as f32 / 40.).min(1.);
            image[(x, y)] = C::from_rgb(
                (12. + light * 0.70) as u8,
                (12. + light * 0.87) as u8,
                (12. + light) as u8,
            );
        }
    }
    ctx.load_texture("graphite", image, Default::default())
}

pub fn background(tex: &TextureHandle, p: &Painter) -> Source {
    let mut bounds = p.ctx().content_rect();
    bounds.max.y = bounds.top() + 768.;
    Source {
        texture: tex.id(),
        bounds,
        uv: Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
    }
}

// Superelliptic glass profile, then Snell's law for an air-to-glass ray.
// Distances and thickness are in logical points, independent of display DPI.
fn bend(t: f32, bezel: f32, thickness: f32, ior: f32) -> f32 {
    let height = |x: f32| (1. - (1. - x).powi(4)).sqrt().sqrt();
    let h = height(t);
    let slope = (height((t + 0.001).min(1.)) - h) * 1000. * thickness / bezel;
    let incidence = slope.atan();
    let transmitted = (incidence.sin() / ior).clamp(-1., 1.).asin();
    h * thickness * (slope - transmitted.tan())
}

impl Source {
    pub fn paint_background(self, p: &Painter) {
        p.image(self.texture, self.bounds, self.uv, C::WHITE);
    }

    fn mesh(self, rect: Rect, radius: f32, lens: Lens) -> Mesh {
        thread_local! {
            static TEMPLATES: std::cell::RefCell<Vec<(Vec2, f32, Lens, Mesh)>> = const {std::cell::RefCell::new(Vec::new())};
        }
        let size = rect.size();
        let mut mesh = TEMPLATES.with_borrow_mut(|cache| {
            if let Some(entry) = cache
                .iter()
                .find(|(s, r, l, _)| *s == size && *r == radius && *l == lens)
            {
                return entry.3.clone();
            }
            let mesh = Self::template(Rect::from_min_size(egui::Pos2::ZERO, size), radius, lens);
            if cache.len() >= 24 {
                cache.remove(0);
            }
            cache.push((size, radius, lens, mesh.clone()));
            mesh
        });
        mesh.texture_id = self.texture;
        let scale = self.uv.size() / self.bounds.size();
        let origin = self.uv.min + (rect.min - self.bounds.min) * scale;
        for v in &mut mesh.vertices {
            v.pos += rect.min.to_vec2();
            v.uv = origin + v.uv.to_vec2() * scale;
        }
        mesh
    }

    // Cache local positions and refracted sample points only, never textures.
    fn template(rect: Rect, radius: f32, lens: Lens) -> Mesh {
        const SEGMENTS: usize = 6;
        const N: u32 = (4 * (SEGMENTS + 1)) as u32;
        let radius = radius.min(rect.size().min_elem() * 0.5);
        let (width, thickness, index, limit, shade) = match lens {
            Lens::Control => (8., 1.95, 1.62, rect.size().min_elem() * 0.60, 48.),
            Lens::ThinCard => (5., 0.92, 1.5, 4., 30.),
        };
        let bezel = (radius - 1.).clamp(1., width);
        let mut mesh = Mesh::default();
        let rings: &[f32] = match lens {
            Lens::ThinCard => &[0., 0.05, 0.18, 0.4, 0.65, 1.],
            Lens::Control => &[0., 0.05, 0.15, 0.25, 0.36, 0.48, 0.66, 0.84, 1.],
        };
        mesh.vertices.reserve(N as usize * rings.len() + 1);
        mesh.indices.reserve(N as usize * (rings.len() * 6 - 3));
        let inner = rect.shrink(radius);
        let centers = [
            inner.right_bottom(),
            inner.left_bottom(),
            inner.left_top(),
            inner.right_top(),
        ];
        let normals: [Vec2; N as usize] = std::array::from_fn(|i| {
            let quadrant = i / (SEGMENTS + 1);
            let fraction = (i % (SEGMENTS + 1)) as f32 / SEGMENTS as f32;
            Vec2::angled((quadrant as f32 + fraction) * std::f32::consts::FRAC_PI_2)
        });
        // Denser rings at the steep outer lip. The flat core uses a single fan.
        for (ring, &t) in rings.iter().enumerate() {
            // Bound the steep lip to keep small lenses from sampling across the opposite edge.
            let shift = limit * (bend(t, bezel, bezel * thickness, index) / limit).tanh();
            let base = ring as u32 * N;
            for (i, n) in normals.iter().enumerate() {
                let point = centers[i / (SEGMENTS + 1)] + *n * (radius - t * bezel);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: point,
                    uv: point - *n * shift,
                    color: C::from_gray((255. - shade * (1. - t).powi(3)) as u8),
                });
                if ring > 0 {
                    let a = base + i as u32;
                    let b = base + (i as u32 + 1) % N;
                    mesh.add_triangle(a - N, b - N, b);
                    mesh.add_triangle(a - N, b, a);
                }
            }
        }
        let center = mesh.vertices.len() as u32;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.center(),
            uv: rect.center(),
            color: C::WHITE,
        });
        for i in 0..N {
            mesh.add_triangle(center, center - N + i, center - N + (i + 1) % N);
        }
        mesh
    }

    pub fn lens(self, p: &Painter, r: Rect, radius: f32) {
        if r.intersects(p.clip_rect()) && r.size().min_elem() >= 4. {
            p.add(self.mesh(r, radius, Lens::Control));
        }
    }

    pub fn card(self, p: &Painter, r: Rect) {
        if r.intersect(p.clip_rect()).is_positive() {
            p.add(self.mesh(r, crate::style::RADIUS.into(), Lens::ThinCard));
        }
    }
}
