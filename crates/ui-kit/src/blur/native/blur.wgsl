// Torno's panel blur: the ground behind the 3D view, the filter that halves and doubles the
// picture, the backing under a panel and the final copy. One triangle covers the target in every
// pass, and `Settings` means what each pass says it means.

struct Settings {
    // Filter: distance between samples, in texels of the picture read.
    reach: f32,
    // Filter: 1 when the picture read holds sRGB values the sampler does not decode.
    decode: f32,
    // Ground and backing: 1 when the target encodes sRGB itself.
    encodes: f32,
    // Backing: how opaque it is.
    opacity: f32,
    // Ground: the 3D view. Backing: the panel. Left, top, right, bottom in pixels.
    area: vec4<f32>,
    // Ground: where the view may paint. Backing: the corner radii (nw, ne, sw, se).
    bounds: vec4<f32>,
    // Ground: the view's top and bottom colours, and the colour around it.
    top: vec4<f32>,
    bottom: vec4<f32>,
    around: vec4<f32>,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_clamp: sampler;
@group(0) @binding(2) var<uniform> settings: Settings;

struct Corner {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn cover(@builtin(vertex_index) index: u32) -> Corner {
    // (0,0), (2,0), (0,2): the target is the square inside this triangle.
    let uv = vec2<f32>(f32(index % 2u) * 2.0, f32(index / 2u) * 2.0);
    var corner: Corner;
    corner.at = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    corner.uv = uv;
    return corner;
}

fn to_linear(colour: vec3<f32>) -> vec3<f32> {
    let low = colour / 12.92;
    let high = pow((max(colour, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(low, high, colour > vec3<f32>(0.04045));
}

fn to_srgb(colour: vec3<f32>) -> vec3<f32> {
    let low = colour * 12.92;
    let high = 1.055 * pow(max(colour, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(low, high, colour > vec3<f32>(0.0031308));
}

// ------------------------------------------------------------------ the filter

fn texel(at: vec2<i32>) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(picture)) - 1;
    let stored = textureLoad(picture, clamp(at, vec2<i32>(0), last), 0);
    return vec4<f32>(to_linear(stored.rgb), stored.a);
}

// The picture at `uv`, as light. sRGB values must be decoded before they are mixed, so a picture
// the sampler does not decode is mixed here from its four nearest texels.
fn light(uv: vec2<f32>) -> vec4<f32> {
    if settings.decode < 0.5 {
        return textureSampleLevel(picture, smooth_clamp, uv, 0.0);
    }
    let at = uv * vec2<f32>(textureDimensions(picture)) - 0.5;
    let first = vec2<i32>(floor(at));
    let part = fract(at);
    let above = mix(texel(first), texel(first + vec2<i32>(1, 0)), part.x);
    let below = mix(texel(first + vec2<i32>(0, 1)), texel(first + vec2<i32>(1, 1)), part.x);
    return mix(above, below, part.y);
}

fn sample_step() -> vec2<f32> {
    return settings.reach / vec2<f32>(textureDimensions(picture));
}

// The four samples diagonally around `uv`, added up.
fn diagonals(uv: vec2<f32>, by: vec2<f32>) -> vec4<f32> {
    let across = vec2<f32>(by.x, -by.y);
    return light(uv - by) + light(uv + across) + light(uv - across) + light(uv + by);
}

@fragment
fn shrink(in: Corner) -> @location(0) vec4<f32> {
    return 0.5 * light(in.uv) + 0.125 * diagonals(in.uv, sample_step());
}

@fragment
fn grow(in: Corner) -> @location(0) vec4<f32> {
    let by = sample_step();
    let x = vec2<f32>(2.0 * by.x, 0.0);
    let y = vec2<f32>(0.0, 2.0 * by.y);
    let straight = light(in.uv - x) + light(in.uv + x) + light(in.uv - y) + light(in.uv + y);
    return (straight + 2.0 * diagonals(in.uv, by)) / 12.0;
}

// ------------------------------------------------------------------ what is drawn

fn inside(at: vec2<f32>, frame: vec4<f32>) -> bool {
    return all(at >= frame.xy) && all(at < frame.zw);
}

@fragment
fn ground(in: Corner) -> @location(0) vec4<f32> {
    let at = in.at.xy;
    var colour = settings.around.rgb;
    if inside(at, settings.area) && inside(at, settings.bounds) {
        let height = max(settings.area.w - settings.area.y, 1.0);
        colour = mix(settings.top.rgb, settings.bottom.rgb, saturate((at.y - settings.area.y) / height));
    }
    return vec4<f32>(select(colour, to_linear(colour), settings.encodes > 0.5), 1.0);
}

// How far `at` (from the panel's middle) is outside a panel of `extent` half its size with round corners.
fn outside_by(at: vec2<f32>, extent: vec2<f32>) -> f32 {
    let row = select(settings.bounds.zw, settings.bounds.xy, at.y < 0.0);
    let radius = min(select(row.y, row.x, at.x < 0.0), min(extent.x, extent.y));
    let past = abs(at) - extent + radius;
    return length(max(past, vec2<f32>(0.0))) + min(max(past.x, past.y), 0.0) - radius;
}

@fragment
fn backing(in: Corner) -> @location(0) vec4<f32> {
    let extent = 0.5 * (settings.area.zw - settings.area.xy);
    let distance = outside_by(in.at.xy - settings.area.xy - extent, extent);
    let cover = saturate(0.5 - distance) * settings.opacity;
    let uv = in.at.xy / vec2<f32>(textureDimensions(picture));
    // The interface's own shapes are covered in sRGB values, so the backing is too: its edge then
    // matches the panel's over it.
    let covered = to_srgb(textureSampleLevel(picture, smooth_clamp, uv, 0.0).rgb) * cover;
    return vec4<f32>(select(covered, to_linear(covered), settings.encodes > 0.5), cover);
}

@fragment
fn show(in: Corner) -> @location(0) vec4<f32> {
    return textureSampleLevel(picture, smooth_clamp, in.uv, 0.0);
}
