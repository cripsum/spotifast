//! Drawing a background with all of its effects in one pass.
//!
//! Blur reads a spiral of samples from the picture's smaller mip levels,
//! which stays smooth and costs the same at any radius.

use std::sync::Arc;

use eframe::glow::{self, HasContext};

use super::media::Frame;
use super::{Background, Fit, Overlay};

/// Everything the shader needs besides the picture.
pub struct Look {
    pub background: Background,
    pub accent: [f32; 3],
    pub base: [f32; 3],
    pub time: f32,
    pub drift: bool,
    pub bass: f32,
    pub fade: f32,
}

#[derive(Default)]
pub struct Gpu {
    ready: Option<Ready>,
    /// A context that cannot run the shader, so it is not tried every frame.
    refused: Option<Arc<glow::Context>>,
}

struct Ready {
    /// Kept to notice that the window got a new context, whose objects these
    /// are not: closing to the tray and opening again makes one.
    gl: Arc<glow::Context>,
    program: glow::Program,
    vertices: glow::VertexArray,
    texture: glow::Texture,
    size: (u32, u32),
    shown: Option<Arc<Frame>>,
}

const VERTEX: &str = r"
out vec2 v_uv;
void main() {
    vec2 corner = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = vec2(corner.x, 1.0 - corner.y);
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}
";

const FRAGMENT: &str = r"
uniform sampler2D u_tex;
uniform vec2 u_view;
uniform vec2 u_image;
uniform int u_fit;
uniform float u_zoom;
uniform vec2 u_focus;
uniform float u_flip;
uniform float u_blur;
uniform vec4 u_grade;      // brightness, contrast, saturation, hue
uniform vec3 u_accent;
uniform vec3 u_base;
uniform float u_tint;
uniform float u_vignette;
uniform float u_grain;
uniform float u_pixel;
uniform int u_overlay;
uniform float u_scale;     // pixels per point
uniform float u_time;
uniform float u_fade;

in vec2 v_uv;
out vec4 o_colour;

float hash(vec2 p) {
    vec3 q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

// Where a view position falls in the picture.
vec2 place(vec2 at, vec2 shown) {
    return u_focus * (1.0 - shown) + at * shown;
}

vec3 texel(vec2 uv, float lod) {
    vec4 c = textureLod(u_tex, uv, lod);
    return mix(u_base, c.rgb, c.a);
}

// `shown` is how much of the picture the view spans, `radius` is in pixels.
vec3 look(vec2 uv, vec2 shown, float radius) {
    vec2 per_pixel = shown * u_image / u_view;
    float density = max(max(per_pixel.x, per_pixel.y), 1e-4);
    if (radius < 0.5) {
        return texel(uv, max(log2(density), 0.0));
    }
    const int TAPS = 32;
    float lod = max(log2(radius * density * 0.42), 0.0);
    vec3 sum = vec3(0.0);
    float total = 0.0;
    for (int i = 0; i < TAPS; i++) {
        float d = sqrt((float(i) + 0.5) / float(TAPS));
        float a = float(i) * 2.39996323;
        vec2 offset = vec2(cos(a), sin(a)) * d * radius / u_view * shown;
        float w = exp(-2.2 * d * d);
        sum += texel(uv + offset, lod) * w;
        total += w;
    }
    return sum / total;
}

vec3 grade(vec3 c) {
    c = (c - 0.5) * u_grade.y + 0.5;
    c *= u_grade.x;
    float grey = dot(c, vec3(0.299, 0.587, 0.114));
    c = mix(vec3(grey), c, u_grade.z);
    if (abs(u_grade.w) > 0.001) {
        // Turn round the grey axis.
        vec3 k = vec3(0.57735027);
        float s = sin(u_grade.w);
        float n = cos(u_grade.w);
        c = c * n + cross(k, c) * s + k * dot(k, c) * (1.0 - n);
    }
    grey = clamp(dot(c, vec3(0.299, 0.587, 0.114)), 0.0, 1.0);
    vec3 toned = grey < 0.5
        ? u_accent * grey * 2.0
        : mix(u_accent, vec3(1.0), grey * 2.0 - 1.0);
    return clamp(mix(c, toned, u_tint), 0.0, 1.0);
}

// Flakes and petals: cells that fall, each with one shape in it. The colour
// is multiplied by its opacity, as the rain's is.
vec4 falling(vec2 p, bool petals) {
    vec4 sum = vec4(0.0);
    for (int i = 0; i < 5; i++) {
        float depth = float(i);
        float cell = mix(150.0, 60.0, depth / 4.0);
        float speed = mix(75.0, 24.0, depth / 4.0) * (petals ? 0.8 : 1.0);
        vec2 q = p + vec2(depth * 137.0, 0.0);
        q.y -= u_time * speed;
        q.x -= u_time * speed * (petals ? 0.55 : 0.12);
        vec2 id = floor(q / cell);
        vec2 r = vec2(hash(id + depth * 17.0), hash(id.yx + depth * 31.0 + 5.0));
        if (petals && r.x > 0.55) continue;
        vec2 centre = 0.25 + 0.5 * r;
        centre.x += 0.16 * sin(u_time * (0.5 + r.y) + r.x * 6.283);
        vec2 d = (fract(q / cell) - centre) * cell;
        float size = cell * (petals ? 0.062 : 0.026) * (0.6 + 0.8 * r.y);
        float a;
        vec3 colour;
        if (petals) {
            float turn = u_time * (0.5 + r.x) + r.y * 6.283;
            d = mat2(cos(turn), -sin(turn), sin(turn), cos(turn)) * d;
            d.y /= 0.35 + 0.3 * abs(sin(turn * 1.3));
            // A drop that narrows to one end.
            d.y *= 1.0 + 0.45 * d.x / size;
            a = 1.0 - smoothstep(size * 0.8, size * 1.1, length(d));
            colour = mix(u_accent, vec3(1.0), 0.45 + 0.3 * r.y);
        } else {
            a = 1.0 - smoothstep(size * 0.2, size, length(d));
            colour = vec3(1.0);
        }
        a *= mix(0.85, 0.4, depth / 4.0);
        // Near ones come first, so each later one goes behind.
        sum += vec4(colour, 1.0) * a * (1.0 - sum.a);
    }
    return sum;
}

vec4 rain(vec2 p) {
    float sum = 0.0;
    for (int i = 0; i < 3; i++) {
        float depth = float(i);
        vec2 cell = vec2(mix(26.0, 13.0, depth / 2.0), mix(230.0, 120.0, depth / 2.0));
        vec2 q = p;
        q.x += p.y * 0.12 + depth * 53.0;
        float column = floor(q.x / cell.x);
        q.y -= u_time * mix(950.0, 520.0, depth / 2.0) * (0.8 + 0.4 * hash(vec2(column, depth)));
        q.y += hash(vec2(column, depth + 9.0)) * 900.0;
        vec2 id = vec2(column, floor(q.y / cell.y));
        float r = hash(id + depth * 7.0);
        if (r > 0.5) continue;
        vec2 f = fract(q / cell);
        float line = 1.0 - smoothstep(0.0, 1.1, abs(f.x - 0.5) * cell.x);
        float body = smoothstep(0.15, 0.6, f.y) * (1.0 - smoothstep(0.6, 0.63, f.y));
        sum += line * body * mix(0.4, 0.2, depth / 2.0);
    }
    return vec4(0.85, 0.92, 1.0, 1.0) * min(sum, 0.7);
}

void main() {
    vec2 at = v_uv;
    if (u_pixel > 0.5) {
        vec2 block = vec2(u_pixel) / u_view;
        at = (floor(at / block) + 0.5) * block;
    }
    if (u_flip > 0.5) at.x = 1.0 - at.x;

    vec2 ratio = u_view / u_image;
    float cover = max(ratio.x, ratio.y);
    vec2 shown;
    if (u_fit == 1) shown = ratio / (min(ratio.x, ratio.y) * u_zoom);
    else if (u_fit == 2) shown = vec2(1.0 / u_zoom);
    else if (u_fit == 3) shown = ratio / (u_scale * u_zoom);
    else shown = ratio / (cover * u_zoom);

    vec2 uv = place(at, shown);
    vec3 c = look(uv, shown, u_blur);
    if (u_fit == 1) {
        // The bars beside the whole picture are a blurred copy of it.
        vec2 outside = max(-uv, uv - 1.0) / shown * u_view;
        float bars = smoothstep(-0.5, 0.5, max(outside.x, outside.y));
        if (bars > 0.0) {
            vec2 wide = ratio / cover;
            vec3 behind = look(place(at, wide), wide, max(u_blur, 48.0 * u_scale)) * 0.6;
            c = mix(c, behind, bars);
        }
    }
    c = grade(c);

    vec2 points = v_uv * u_view / u_scale;
    vec4 over = vec4(0.0);
    if (u_overlay == 1) over = falling(points, false);
    else if (u_overlay == 2) over = rain(points);
    else if (u_overlay == 3) over = falling(points, true);
    c = c * (1.0 - over.a) + over.rgb;
    if (u_overlay == 4) c *= 0.82 + 0.18 * sin(points.y * 3.14159265);

    vec2 edge = v_uv - 0.5;
    c = mix(c, u_base * 0.25, u_vignette * smoothstep(0.25, 0.85, length(edge) * 1.25));
    if (u_grain > 0.0) {
        float n = hash(floor(gl_FragCoord.xy) + fract(u_time) * 619.0) - 0.5;
        c += n * u_grain;
    }
    // Half a level of noise keeps wide blurs from banding.
    c += (hash(gl_FragCoord.xy + 11.0) - 0.5) / 255.0;
    o_colour = vec4(clamp(mix(u_base, c, u_fade), 0.0, 1.0), 1.0);
}
";

impl Gpu {
    pub fn paint(
        &mut self,
        gl: &Arc<glow::Context>,
        frame: &Arc<Frame>,
        look: &Look,
        info: &egui::PaintCallbackInfo,
    ) {
        if self
            .ready
            .as_ref()
            .is_some_and(|ready| !Arc::ptr_eq(&ready.gl, gl))
        {
            self.ready = None;
        }
        if self.ready.is_none() {
            if self
                .refused
                .as_ref()
                .is_some_and(|refused| Arc::ptr_eq(refused, gl))
            {
                return;
            }
            match Ready::new(gl) {
                Ok(ready) => self.ready = Some(ready),
                Err(error) => {
                    log::warn!("backgrounds need a newer OpenGL: {error}");
                    self.refused = Some(gl.clone());
                    return;
                }
            }
        }
        if let Some(ready) = &mut self.ready {
            ready.upload(frame);
            ready.draw(look, info);
        }
    }
}

impl Ready {
    fn new(gl: &Arc<glow::Context>) -> Result<Self, String> {
        let version = gl.version();
        if version.major < 3 {
            return Err(format!("{}.{}", version.major, version.minor));
        }
        let header = if version.is_embedded {
            "#version 300 es\nprecision highp float;\nprecision highp int;\n"
        } else if (version.major, version.minor) >= (3, 2) {
            "#version 150\n"
        } else {
            "#version 130\n"
        };
        // SAFETY: called from egui's painter with its context current, and
        // every object is made and used with that same context.
        unsafe {
            let program = gl.create_program()?;
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &format!("{header}{source}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let log = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    gl.delete_program(program);
                    return Err(log);
                }
                gl.attach_shader(program, shader);
                // Lives on with the program.
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                let log = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(log);
            }
            let vertices = gl.create_vertex_array()?;
            let texture = gl.create_texture()?;
            Ok(Self {
                gl: gl.clone(),
                program,
                vertices,
                texture,
                size: (0, 0),
                shown: None,
            })
        }
    }

    fn upload(&mut self, frame: &Arc<Frame>) {
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| Arc::ptr_eq(shown, frame))
        {
            return;
        }
        let gl = &self.gl;
        let (width, height) = (frame.width as i32, frame.height as i32);
        // SAFETY: as in `new`. The pixels are exactly width * height * 4
        // bytes, which `media` guarantees, and the unpack state is the
        // default but for what is set here and put back.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let pixels = glow::PixelUnpackData::Slice(Some(&frame.rgba));
            if self.size == (frame.width, frame.height) {
                gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    0,
                    0,
                    width,
                    height,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    pixels,
                );
            } else {
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    width,
                    height,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    pixels,
                );
                self.size = (frame.width, frame.height);
            }
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR_MIPMAP_LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
        }
        self.shown = Some(frame.clone());
    }

    fn draw(&self, look: &Look, info: &egui::PaintCallbackInfo) {
        let gl = &self.gl;
        let program = self.program;
        let settings = &look.background;
        let viewport = info.viewport_in_pixels();
        let scale = info.pixels_per_point;
        let swell = 1.0 + look.bass * settings.pulse / 100.0 * 0.12;
        let mut zoom = (settings.zoom / 100.0).clamp(1.0, 3.0) * swell;
        let mut focus = [settings.focus_x / 100.0, settings.focus_y / 100.0];
        if settings.drift && look.drift {
            // Room to move in, and a path that takes minutes to repeat.
            zoom *= 1.12;
            focus[0] += (look.time * 0.047).sin() * 0.35;
            focus[1] += (look.time * 0.031).cos() * 0.35;
        }
        let focus = focus.map(|at| at.clamp(0.0, 1.0));
        let fit = match settings.fit {
            Fit::Cover => 0,
            Fit::Contain => 1,
            Fit::Stretch => 2,
            Fit::Tile => 3,
        };
        let overlay = match settings.overlay {
            Overlay::None => 0,
            Overlay::Snow => 1,
            Overlay::Rain => 2,
            Overlay::Petals => 3,
            Overlay::Scanlines => 4,
        };
        let wrap = if settings.fit == Fit::Tile {
            glow::REPEAT
        } else {
            glow::CLAMP_TO_EDGE
        } as i32;
        // SAFETY: as in `new`. egui sets its own state again after a paint
        // callback.
        unsafe {
            gl.use_program(Some(program));
            gl.bind_vertex_array(Some(self.vertices));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, wrap);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, wrap);
            let at = |name: &str| gl.get_uniform_location(program, name);
            let one = |name: &str, value: f32| gl.uniform_1_f32(at(name).as_ref(), value);
            let int = |name: &str, value: i32| gl.uniform_1_i32(at(name).as_ref(), value);
            let two = |name: &str, x: f32, y: f32| gl.uniform_2_f32(at(name).as_ref(), x, y);
            let three = |name: &str, [x, y, z]: [f32; 3]| {
                gl.uniform_3_f32(at(name).as_ref(), x, y, z);
            };
            int("u_tex", 0);
            two(
                "u_view",
                viewport.width_px.max(1) as f32,
                viewport.height_px.max(1) as f32,
            );
            two("u_image", self.size.0 as f32, self.size.1 as f32);
            int("u_fit", fit);
            one("u_zoom", zoom);
            two("u_focus", focus[0], focus[1]);
            one("u_flip", f32::from(u8::from(settings.flip)));
            one("u_blur", settings.blur.clamp(0.0, 200.0) * scale);
            gl.uniform_4_f32(
                at("u_grade").as_ref(),
                settings.brightness / 100.0,
                settings.contrast / 100.0,
                settings.saturation / 100.0,
                settings.hue.to_radians(),
            );
            three("u_accent", look.accent);
            three("u_base", look.base);
            one("u_tint", (settings.tint / 100.0).clamp(0.0, 1.0));
            one("u_vignette", (settings.vignette / 100.0).clamp(0.0, 1.0));
            one("u_grain", (settings.grain / 100.0).clamp(0.0, 1.0) * 0.35);
            one("u_pixel", settings.pixelate * scale);
            int("u_overlay", overlay);
            one("u_scale", scale);
            one("u_time", look.time);
            one("u_fade", look.fade);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }
}
