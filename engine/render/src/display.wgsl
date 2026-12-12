struct Frame {
    // xy = canvas origin on screen, z = scale, w = view (0 colour, 1 gray, 2 values)
    view: vec4f,
    // xy = canvas size, z = number of cuts,
    // w = outlines (0 off, 1 over, 2 lines, 3 inverted lines)
    canvas: vec4f,
    // rgb, a = opacity
    brush: vec4f,
    // x = erasing, y = mirrored, z = outline width in screen pixels,
    // w = number of palette colours
    misc: vec4f,
    // xy = canvas pixel to value texture coordinate
    value_scale: vec4f,
    cuts: array<vec4f, 4>,
    // xy = origin, zw = spacing, in canvas pixels
    grid: vec4f,
    // rgb, a = opacity
    grid_color: vec4f,
    // x = line width in screen pixels, y = diagonals, z = shown,
    // w = screen pixels per label font pixel (0: no labels)
    grid_style: vec4f,
    // left, top, right, bottom of the focused cell, in canvas pixels
    focus: vec4f,
    // x = how far the rest is faded out (0: nothing focused),
    // yz = cosine and sine of the canvas rotation
    focus_style: vec4f,
    // brightness, contrast, saturation
    adjust: vec4f,
    // x = 0 none, 1 colour the group, 2 hide the others; y = the group
    select: vec4f,
    select_color: vec4f,
    palette: array<vec4f, 12>,
    // x = opacity, y = blend (0 normal, 1 multiply, 2 screen, 3 overlay),
    // z = clipped to the layer below, w = visible; bottom layer first
    layers: array<vec4f, 8>,
    // x = number of layers, y = the layer being drawn on,
    // z = how far the reference fades to white
    layer_info: vec4f,
}

@group(0) @binding(0) var<uniform> f: Frame;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var values: texture_2d<f32>;
@group(0) @binding(3) var paint: texture_2d_array<f32>;
@group(0) @binding(4) var stroke: texture_2d<f32>;
@group(0) @binding(5) var predicted: texture_2d<f32>;
@group(0) @binding(6) var smooth_sampler: sampler;

@vertex
fn full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

fn value_at(p: vec2f) -> f32 {
    return textureSampleLevel(values, smooth_sampler, p * f.value_scale.xy, 0.0).r;
}

fn group_at(p: vec2f) -> u32 {
    let v = floor(value_at(min(p, f.canvas.xy - 0.5)) * 255.0 + 0.5);
    var g = 0u;
    for (var i = 0u; i < u32(f.canvas.z); i++) {
        if v >= f.cuts[i / 4u][i % 4u] {
            g++;
        }
    }
    return g;
}

fn adjusted(c: vec3f) -> vec3f {
    let k = clamp((c - 0.5) * f.adjust.y + 0.5 + f.adjust.x, vec3f(0.0), vec3f(1.0));
    let gray = dot(k, vec3f(0.299, 0.587, 0.114));
    return clamp(mix(vec3f(gray), k, f.adjust.z), vec3f(0.0), vec3f(1.0));
}

fn group_colour(g: u32) -> vec3f {
    if f.select.x > 0.5 {
        let chosen = g == u32(f.select.y);
        if f.select.x < 1.5 {
            if chosen {
                return f.select_color.rgb;
            }
        } else if !chosen {
            // Whichever of white and black the chosen group stands out from.
            return vec3f(select(0.0, 1.0, f.select.y * 2.0 < f.canvas.z));
        }
    }
    if f.misc.w > 0.5 {
        return f.palette[min(g, u32(f.misc.w) - 1u)].rgb;
    }
    if f.canvas.z < 0.5 {
        return vec3f(128.0 / 255.0);
    }
    return vec3f(floor(f32(g) * 255.0 / f.canvas.z) / 255.0);
}

fn on_outline(p: vec2f) -> bool {
    let d = max(f.misc.z / f.view.z, 1.0);
    let here = group_at(p);
    return here != group_at(p + vec2f(d, 0.0)) || here != group_at(p + vec2f(0.0, d));
}

// Distance to the nearest line of one direction, ignoring the image's border.
fn line_distance(p: f32, origin: f32, spacing: f32, length: f32) -> f32 {
    let line = origin + round((p - origin) / spacing) * spacing;
    if line < 0.5 || line > length - 0.5 {
        return 1e6;
    }
    return abs(p - line);
}

// How much of this pixel the grid covers, 0 to 1.
fn grid_cover(p: vec2f) -> f32 {
    var d = min(
        line_distance(p.x, f.grid.x, f.grid.z, f.canvas.x),
        line_distance(p.y, f.grid.y, f.grid.w, f.canvas.y),
    );
    if f.grid_style.y > 0.5 {
        let cell = f.grid.zw;
        let q = fract((p - f.grid.xy) / cell) * cell;
        let diagonal = length(cell);
        let rising = abs(q.x * cell.y + q.y * cell.x - cell.x * cell.y) / diagonal;
        let falling = abs(q.x * cell.y - q.y * cell.x) / diagonal;
        d = min(d, min(rising, falling));
    }
    return clamp(f.grid_style.x * 0.5 + 0.5 - d * f.view.z, 0.0, 1.0);
}

// 0-9 then A-Z, 3 x 5 pixels each: one octal digit per row, top row first.
var<private> GLYPHS: array<u32, 36> = array<u32, 36>(31599u, 11415u, 29671u, 29647u, 23497u, 31183u, 31215u, 29257u, 31727u, 31695u, 11245u, 27566u, 14627u, 27502u, 31143u, 31140u, 14699u, 23533u, 29847u, 4714u, 23469u, 18727u, 24557u, 27501u, 11114u, 27556u, 11123u, 27565u, 14478u, 29842u, 23407u, 23402u, 23549u, 23213u, 23186u, 29351u);

// Which cell a canvas position is in, along one direction, and where it starts.
// A partial cell before the first line counts as cell 0, unless it is a sliver
// (under a quarter of a cell), which gets no number (-1).
fn cell_of(p: f32, origin: f32, spacing: f32) -> vec2f {
    let n = floor((p - origin) / spacing);
    let first = select(0.0, 1.0, origin >= spacing * 0.25);
    return vec2f(n + first, max(origin + n * spacing, 0.0));
}

// Glyph number of character i of a label such as B12 or AC3.
fn label_char(i: u32, column: u32, row: u32, letters: u32, digits: u32) -> u32 {
    if i < letters {
        if letters == 2u && i == 0u {
            return 10u + column / 26u - 1u;
        }
        return 10u + column % 26u;
    }
    var n = row;
    for (var k = i - letters; k + 1u < digits; k++) {
        n /= 10u;
    }
    return n % 10u;
}

// The label in the top-left corner of the cell: 0 none, 1 backing, 2 text.
// `screen` is the pixel's offset from the canvas origin, before rotation.
fn label_at(p: vec2f, screen: vec2f) -> u32 {
    let unit = f.grid_style.w;
    let x = cell_of(p.x, f.grid.x, f.grid.z);
    let y = cell_of(p.y, f.grid.y, f.grid.w);
    if x.x < 0.0 || y.x < 0.0 {
        return 0u;
    }
    let column = u32(x.x);
    let row = u32(y.x) + 1u;
    let letters = select(1u, 2u, column >= 26u);
    var digits = 1u;
    if row >= 10u {
        digits = 2u;
    }
    if row >= 100u {
        digits = 3u;
    }
    let size = vec2f(f32((letters + digits) * 4u + 1u), 7.0);
    // The cell's left edge on screen, which is its right edge when mirrored.
    // Leave out labels that would not fit inside their cell.
    let next = vec2f(
        min(f.grid.x + (floor((p.x - f.grid.x) / f.grid.z) + 1.0) * f.grid.z, f.canvas.x),
        min(f.grid.y + (floor((p.y - f.grid.y) / f.grid.w) + 1.0) * f.grid.w, f.canvas.y),
    );
    let room = (next - vec2f(x.y, y.y)) * f.view.z;
    if any(size * unit + 6.0 > room) {
        return 0u;
    }
    let left = select(x.y, f.canvas.x - next.x, f.misc.y > 0.5);
    let at = floor((screen - (vec2f(left, y.y) * f.view.z + 3.0)) / unit);
    if any(at < vec2f(0.0)) || any(at >= size) {
        return 0u;
    }
    let inside = vec2i(at) - vec2i(1);
    if inside.x < 0 || inside.y < 0 || inside.y > 4 || inside.x % 4 == 3 {
        return 1u;
    }
    let i = u32(inside.x / 4);
    if i >= letters + digits {
        return 1u;
    }
    let bits = GLYPHS[label_char(i, column, row, letters, digits)];
    let bit = u32((4 - inside.y) * 3 + (2 - inside.x % 4));
    return 1u + ((bits >> bit) & 1u);
}

fn blended(mode: f32, under: vec3f, ink: vec3f) -> vec3f {
    if mode < 0.5 {
        return ink;
    }
    if mode < 1.5 {
        return under * ink;
    }
    if mode < 2.5 {
        return under + ink - under * ink;
    }
    let dark = 2.0 * under * ink;
    let light = 1.0 - 2.0 * (1.0 - under) * (1.0 - ink);
    return select(light, dark, under <= vec3f(0.5));
}

// The layers of paint over the reference, the stroke in progress among them.
fn drawing_over(under: vec3f, px: vec2i) -> vec3f {
    let cover = max(textureLoad(stroke, px, 0).r, textureLoad(predicted, px, 0).r);
    let a = cover * f.brush.a;
    var colour = under;
    // The paint that layers above are clipped to.
    var clip_to = 0.0;
    for (var i = 0; i < i32(f.layer_info.x); i++) {
        let layer = f.layers[i];
        var ink = textureLoad(paint, px, i, 0);
        if i == i32(f.layer_info.y) {
            if f.misc.x > 0.5 {
                ink = ink * (1.0 - a);
            } else {
                ink = vec4f(f.brush.rgb * a, a) + ink * (1.0 - a);
            }
        }
        if layer.z < 0.5 {
            clip_to = ink.a * layer.w;
        } else {
            ink = ink * clip_to;
        }
        if layer.w > 0.5 && ink.a > 0.0 {
            let mixed = blended(layer.y, colour, ink.rgb / ink.a);
            colour = mix(colour, mixed, ink.a * layer.x);
        }
    }
    return colour;
}

@fragment
fn show(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let offset = pos.xy - f.view.xy;
    let turned = vec2f(
        f.focus_style.y * offset.x + f.focus_style.z * offset.y,
        f.focus_style.y * offset.y - f.focus_style.z * offset.x,
    );
    var p = turned / f.view.z;
    if f.misc.y > 0.5 {
        p.x = f.canvas.x - p.x;
    }
    if any(p < vec2f(0.0)) || any(p >= f.canvas.xy) {
        return vec4f(0.1, 0.1, 0.1, 1.0);
    }
    let px = vec2i(p);
    let centre = floor(p) + 0.5;

    var base: vec3f;
    if f.view.w < 0.5 {
        base = adjusted(textureLoad(photo, px, 0).rgb);
    } else if f.view.w < 1.5 {
        base = vec3f(value_at(centre));
    } else {
        base = group_colour(group_at(p));
        if f.canvas.w > 1.5 {
            let light = f.canvas.w < 2.5;
            base = vec3f(select(0.0, 1.0, light));
            if on_outline(centre) {
                base = vec3f(select(1.0, 0.0, light));
            }
        } else if f.canvas.w > 0.5 && on_outline(centre) {
            base = vec3f(40.0, 120.0, 255.0) / 255.0;
        }
    }
    base = mix(base, vec3f(1.0), f.layer_info.z);
    if f.grid_style.z > 0.5 {
        base = mix(base, f.grid_color.rgb, grid_cover(p) * f.grid_color.a);
        if f.grid_style.w > 0.0 {
            let label = label_at(p, turned);
            if label == 1u {
                base = base * 0.35;
            } else if label == 2u {
                base = f.grid_color.rgb;
            }
        }
    }
    // Only the reference fades; what you have drawn stays.
    if any(centre < f.focus.xy) || any(centre > f.focus.zw) {
        base = mix(base, vec3f(0.1), f.focus_style.x);
    }

    return vec4f(drawing_over(base, px), 1.0);
}
