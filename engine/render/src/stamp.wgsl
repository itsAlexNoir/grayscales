struct Canvas {
    // xy = canvas size, z = tip hardness, w = paper grain
    size: vec4f,
}

@group(0) @binding(0) var<uniform> canvas: Canvas;

struct Disc {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) disc: vec4f,
}

// A square around each stamp; instance data is x, y, radius, strength.
@vertex
fn corner(@builtin(vertex_index) i: u32, @location(0) disc: vec4f) -> Disc {
    let unit = vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let p = disc.xy + unit * (disc.z + 1.0);
    let ndc = p / canvas.size.xy * 2.0 - 1.0;
    return Disc(vec4f(ndc.x, -ndc.y, 0.0, 1.0), disc);
}

// The paper under a pencil: the same pattern as the CPU brush.
fn grain_at(x: u32, y: u32) -> f32 {
    var h = x * 374761393u + y * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 255u) / 255.0;
}

// The same coverage formula as the CPU brush.
@fragment
fn cover(d: Disc) -> @location(0) vec4f {
    let r = d.disc.z;
    let edge = r * (1.0 - canvas.size.z) + 1.0;
    var c = clamp((r + 0.5 - distance(d.pos.xy, d.disc.xy)) / edge, 0.0, 1.0) * d.disc.w;
    if canvas.size.w > 0.0 {
        let at = vec2u(d.pos.xy);
        c *= 1.0 - canvas.size.w * grain_at(at.x, at.y);
    }
    return vec4f(c);
}
