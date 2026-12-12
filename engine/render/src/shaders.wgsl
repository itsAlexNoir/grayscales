// All passes draw one triangle that covers the target.
@vertex
fn full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

struct Pass {
    // value: x = block size, y = 1 for L*.  blur: xy = direction, z = sigma.
    a: vec4f,
    // value only: brightness, contrast, saturation
    b: vec4f,
}

@group(0) @binding(0) var<uniform> pass_u: Pass;
@group(0) @binding(1) var source: texture_2d<f32>;

fn linear(c: vec3f) -> vec3f {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3f(2.4));
    return select(high, low, c <= vec3f(0.04045));
}

fn adjusted(c: vec3f) -> vec3f {
    let k = clamp((c - 0.5) * pass_u.b.y + 0.5 + pass_u.b.x, vec3f(0.0), vec3f(1.0));
    let gray = dot(k, vec3f(0.299, 0.587, 0.114));
    return clamp(mix(vec3f(gray), k, pass_u.b.z), vec3f(0.0), vec3f(1.0));
}

fn value_of(source_colour: vec3f) -> f32 {
    let c = adjusted(source_colour);
    if pass_u.a.y < 0.5 {
        return dot(c, vec3f(0.299, 0.587, 0.114));
    }
    let y = dot(linear(c), vec3f(0.2126, 0.7152, 0.0722));
    var l = 903.3 * y;
    if y > 0.008856 {
        l = 116.0 * pow(y, 1.0 / 3.0) - 16.0;
    }
    return clamp(l / 100.0, 0.0, 1.0);
}

// Value of each block of the photo: converts and shrinks in one pass.
@fragment
fn value(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let n = i32(pass_u.a.x);
    let origin = vec2i(pos.xy) * n;
    let last = vec2i(textureDimensions(source)) - 1;
    var sum = 0.0;
    for (var y = 0; y < n; y++) {
        for (var x = 0; x < n; x++) {
            sum += value_of(textureLoad(source, min(origin + vec2i(x, y), last), 0).rgb);
        }
    }
    return vec4f(sum / f32(n * n));
}

// One direction of a separable Gaussian.
@fragment
fn blur(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let sigma = pass_u.a.z;
    let radius = i32(ceil(3.0 * sigma));
    let step = vec2i(pass_u.a.xy);
    let here = vec2i(pos.xy);
    let last = vec2i(textureDimensions(source)) - 1;
    var sum = 0.0;
    var weight = 0.0;
    for (var i = -radius; i <= radius; i++) {
        let w = exp(-f32(i * i) / (2.0 * sigma * sigma));
        sum += w * textureLoad(source, clamp(here + step * i, vec2i(0), last), 0).r;
        weight += w;
    }
    return vec4f(sum / weight);
}
