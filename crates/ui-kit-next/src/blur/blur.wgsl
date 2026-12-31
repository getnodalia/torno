// SPDX-License-Identifier: MIT OR Apache-2.0
// The "dual Kawase" blur as Marius Bjorge described it ("Bandwidth-efficient rendering",
// SIGGRAPH 2015): halve with five taps, double with eight, then put the result back inside a
// rounded rectangle. The steps work in linear light.

struct Params {
    // The sample reach in texture coordinates of the picture read.
    step: vec4<f32>,
    // decode sRGB on reading, encode it on writing, opacity.
    flags: vec4<f32>,
    // The surface: left, top, right, bottom in pixels.
    rect: vec4<f32>,
    // Corner radii in pixels: nw, ne, sw, se.
    corners: vec4<f32>,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smoothly: sampler;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn whole(@builtin(vertex_index) index: u32) -> Vertex {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return Vertex(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let curve = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(curve, c / 12.92, c <= vec3<f32>(0.04045));
}

fn to_gamma(c: vec3<f32>) -> vec3<f32> {
    let curve = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(curve, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn texel(at: vec2<i32>) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(picture)) - vec2<i32>(1);
    let c = textureLoad(picture, clamp(at, vec2<i32>(0), last), 0);
    return vec4<f32>(to_linear(c.rgb), c.a);
}

// A filtered sample in linear light. An encoded picture is decoded before it is filtered.
fn tap(uv: vec2<f32>) -> vec4<f32> {
    if p.flags.x < 0.5 {
        return textureSampleLevel(picture, smoothly, uv, 0.0);
    }
    let at = uv * vec2<f32>(textureDimensions(picture)) - vec2<f32>(0.5);
    let base = vec2<i32>(floor(at));
    let f = fract(at);
    let above = mix(texel(base), texel(base + vec2<i32>(1, 0)), f.x);
    let below = mix(texel(base + vec2<i32>(0, 1)), texel(base + vec2<i32>(1, 1)), f.x);
    return mix(above, below, f.y);
}

@fragment
fn down(v: Vertex) -> @location(0) vec4<f32> {
    let s = p.step.xy;
    var sum = tap(v.uv) * 4.0;
    sum += tap(v.uv - s);
    sum += tap(v.uv + s);
    sum += tap(v.uv + vec2<f32>(s.x, -s.y));
    sum += tap(v.uv - vec2<f32>(s.x, -s.y));
    return sum / 8.0;
}

fn doubled(uv: vec2<f32>) -> vec4<f32> {
    let s = p.step.xy;
    var sum = textureSampleLevel(picture, smoothly, uv + vec2<f32>(-2.0 * s.x, 0.0), 0.0);
    sum += textureSampleLevel(picture, smoothly, uv + vec2<f32>(2.0 * s.x, 0.0), 0.0);
    sum += textureSampleLevel(picture, smoothly, uv + vec2<f32>(0.0, -2.0 * s.y), 0.0);
    sum += textureSampleLevel(picture, smoothly, uv + vec2<f32>(0.0, 2.0 * s.y), 0.0);
    sum += textureSampleLevel(picture, smoothly, uv + vec2<f32>(-s.x, -s.y), 0.0) * 2.0;
    sum += textureSampleLevel(picture, smoothly, uv + vec2<f32>(s.x, -s.y), 0.0) * 2.0;
    sum += textureSampleLevel(picture, smoothly, uv + vec2<f32>(-s.x, s.y), 0.0) * 2.0;
    sum += textureSampleLevel(picture, smoothly, uv + vec2<f32>(s.x, s.y), 0.0) * 2.0;
    return sum / 12.0;
}

@fragment
fn up(v: Vertex) -> @location(0) vec4<f32> {
    return doubled(v.uv);
}

@fragment
fn composite(v: Vertex) -> @location(0) vec4<f32> {
    let extent = (p.rect.zw - p.rect.xy) * 0.5;
    let offset = v.position.xy - (p.rect.xy + p.rect.zw) * 0.5;
    var side = p.corners.xy;
    if offset.y >= 0.0 {
        side = p.corners.zw;
    }
    let radius = select(side.y, side.x, offset.x < 0.0);
    let q = abs(offset) - extent + vec2<f32>(radius);
    let outside = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
    let cover = clamp(0.5 - outside, 0.0, 1.0) * p.flags.z;
    var colour = doubled(v.uv).rgb;
    if p.flags.y > 0.5 {
        colour = to_gamma(colour);
    }
    return vec4<f32>(colour, cover);
}

@fragment
fn copy(v: Vertex) -> @location(0) vec4<f32> {
    return textureLoad(picture, vec2<i32>(v.position.xy), 0);
}
