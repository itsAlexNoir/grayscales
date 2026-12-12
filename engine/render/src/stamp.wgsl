struct Canvas {
    size: vec4f,
}

@group(0) @binding(0) var<uniform> canvas: Canvas;

struct Disc {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) disc: vec3f,
}

// A square around each stamp; instance data is x, y, radius.
@vertex
fn corner(@builtin(vertex_index) i: u32, @location(0) disc: vec3f) -> Disc {
    let unit = vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let p = disc.xy + unit * (disc.z + 1.0);
    let ndc = p / canvas.size.xy * 2.0 - 1.0;
    return Disc(vec4f(ndc.x, -ndc.y, 0.0, 1.0), disc);
}

// Antialiased coverage, the same formula as the CPU brush.
@fragment
fn cover(d: Disc) -> @location(0) vec4f {
    return vec4f(clamp(d.disc.z + 0.5 - distance(d.pos.xy, d.disc.xy), 0.0, 1.0));
}
