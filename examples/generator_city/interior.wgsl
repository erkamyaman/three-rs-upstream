fn buildingInterior(part: f32, center: vec3<f32>, size: vec2<f32>, position: vec3<f32>, normal: vec3<f32>, camera: vec3<f32>) -> vec4<f32> {
    // SkyscraperGenerator interior() and shopInterior(). Trace in the local
    // frame of a shared room, so adjacent panes see the same furniture.
    if (part != 4.0 && part != 6.0) { return vec4f(0); }
    let shop = part == 6.0;
    let axis = normalize(cross(vec3f(0, 1, 0), normal));
    let delta = position - center;
    let ray = normalize(position - camera);
    let origin = vec3f(dot(delta, axis), delta.y, 0);
    let dir = vec3f(dot(ray, axis), ray.y, -dot(ray, normal));
    let depth = size.y * select(1.55, 2.4, shop);
    let hi = vec3f(size * 0.5, 0.1 + depth);
    let lo = vec3f(-hi.xy, 0.1);
    let far = max((lo - origin) / dir, (hi - origin) / dir);
    var best = min(far.x, min(far.y, far.z));
    let hit = origin + dir * best;
    let q = (hit - lo) / (hi - lo);
    let back = q.z > 0.998;
    let ceiling = q.y > 0.998;
    let ground = q.y < 0.002;

    // The add-on salts each PCG draw by round((kx + ky * 7 + kz * 13) * 100).
    let cell = vec3u(floor(center * 2.0) + 2097152.0) * vec3u(73856093u, 19349663u, 83492791u);
    let key = cell.x ^ cell.y ^ cell.z;
    let seed = roomHash(key + 105097u);
    let seed2 = roomHash(key + 119831u);
    let lit = step(select(0.8, 0.18, shop), roomHash(key + 79599u));
    let market = roomHash(key + 34690u) >= 0.45;
    let warmth = roomHash(key + 86350u);
    let cool = roomHash(key + 59550u);
    let selector = roomHash(key + 25910u);
    var light = select(mix(paint(0xffb845u), paint(0xffe49cu), warmth),
                       mix(paint(0xdfe8ffu), paint(0x9fb6ffu), cool), selector > 0.88);
    if (shop) {
        light = select(mix(paint(0xeef2f6u), paint(0xdfe8ffu), cool),
                       mix(paint(0xffd9a0u), paint(0xffeacbu), warmth), selector > 0.65);
    }
    let fade = select(0.42, mix(0.25, 0.6, lit), shop);
    let shelf = mix(paint(0x6b5a43u), paint(0xcfccc4u), step(0.5, seed2));
    var shell: vec3f;
    if (shop) {
        let wall = mix(paint(0xd8d2c6u), paint(0xbfb9aeu), seed);
        if (back) {
            let poster = vec2f(mix(0.3, 0.7, seed), 0.62);
            var showroom = mix(goods(seed2), wall, 0.45);
            showroom = mix(showroom, paint(0xe8e4dau), roomRect(q.xy, poster, vec2f(0.1, 0.14)));
            showroom = mix(showroom, goods(roomHash(key + 41260u)), roomRect(q.xy, poster, vec2f(0.075, 0.1)) * 0.85);
            shell = select(showroom, shelves(q.xy, size.x * 2.5, key + 31u, shelf), market);
        } else if (ceiling) {
            let lamp = abs(fract(q.xz * vec2f(3, 4)) - 0.5);
            shell = mix(paint(0xe9e6dfu), light * mix(0.5, 6.0, lit), step(lamp.x, 0.3) * step(lamp.y, 0.15));
        } else if (ground) {
            let tiles = q.xz * vec2f(8, 10);
            let seam = max(step(0.93, fract(tiles.x)), step(0.93, fract(tiles.y)));
            let terrazzo = mix(paint(0xb5afa2u), paint(0x958f83u), seed2) * (1.0 - seam * 0.35);
            let checker = mix(paint(0x24262au), paint(0xcfccc2u), (floor(tiles.x) + floor(tiles.y)) % 2.0);
            shell = select(terrazzo, checker, roomHash(key + 27510u) > 0.75);
        } else {
            shell = select(wall, shelves(q.zy, depth * 2.5, key + 57u, shelf), market);
        }
    } else {
        let wall = mix(mix(paint(0x9a8b73u), paint(0x6f7a82u), seed), paint(0xb9ad97u), seed2 * 0.6);
        shell = mix(wall, wall * 0.5, smoothstep(0.05, 0.04, q.y));
        if (back) {
            let doorX = mix(0.22, 0.78, seed);
            let door = mix(paint(0x5a4631u), paint(0x39383cu), step(0.5, seed2));
            let picture = vec2f(select(mix(0.18, 0.32, seed2), mix(0.68, 0.82, seed2), doorX < 0.5), 0.56);
            let art = mix(paint(0x2c3a4au), paint(0x7a5a3au), roomHash(key + 11240u));
            shell = mix(shell, door, roomRect(q.xy, vec2f(doorX, 0.33), vec2f(0.085, 0.35)));
            shell = mix(shell, paint(0x141210u), roomRect(q.xy, picture, vec2f(0.075, 0.085)));
            shell = mix(shell, art, roomRect(q.xy, picture, vec2f(0.055, 0.065)));
        } else if (ceiling) {
            let lamp = smoothstep(0.16, 0.13, length(q.xz - 0.5));
            shell = mix(mix(wall, vec3f(1), 0.5), light * mix(1.0, 4.5, lit), lamp);
        } else if (ground) {
            let seam = step(0.94, fract(q.x * 6.0));
            let boards = mix(paint(0x4a3320u), paint(0x6a4c30u), seed) * (1.0 - seam * 0.3);
            let rug = mix(paint(0x7a3b32u), paint(0x3a5760u), seed2);
            shell = mix(boards, rug, roomRect(q.xz, vec2f(0.5, 0.62), vec2f(0.3, 0.26)) * 0.9);
        }
    }
    let edges = smoothstep(vec3f(0), vec3f(0.15), q) * smoothstep(vec3f(0), vec3f(0.15), 1.0 - q);
    let ao = select(select(edges.y, edges.x, ground || ceiling) * edges.z, edges.x * edges.y, back);
    let shaded = shell * mix(0.72, 1.0, ao) * mix(1.0, fade, clamp((hit.z - 0.1) / depth, 0.0, 1.0));
    var result = vec4f(shaded, 1.0);

    // Slab intersections for furniture and drapes, or display plinths,
    // counter, gondola and grille. Keep the closest positive hit.
    for (var i = 0; i < select(6, 7, shop); i++) {
        var a: vec3f;
        var b: vec3f;
        var g = 0.0;
        if (shop) {
            if (i == 0) {
                a = vec3f(lo.x + 0.15, lo.y, 0.16);
                b = vec3f(hi.x - 0.15, lo.y + 0.4, 1.05);
            } else if (i <= 3) {
                g = roomHash(key + 65930u + u32(i - 1) * 100u);
                let g2 = roomHash(key + 38910u + u32(i - 1) * 700u);
                if (g2 <= 0.15) { continue; }
                let cx = hi.x * f32(i - 2) * 0.62;
                let w = mix(0.16, 0.3, g2);
                a = vec3f(cx - w, lo.y + 0.4, 0.35);
                b = vec3f(cx + w, lo.y + 0.4 + mix(0.5, 1.2, g), 0.35 + w * 2.0);
            } else if (i == 4) {
                let cx = mix(lo.x + 0.7, hi.x - 0.7, step(0.5, seed));
                a = vec3f(cx - 0.75, lo.y, 0.1 + depth * 0.5);
                b = vec3f(cx + 0.75, lo.y + 1.0, a.z + 0.65);
            } else if (i == 5) {
                if (!market) { continue; }
                a = vec3f(-0.45, lo.y, 1.3);
                b = vec3f(0.45, lo.y + 1.5, hi.z - 1.2);
            } else {
                if (lit > 0.5 || roomHash(key + 39650u) < 0.45) { continue; }
                a = lo;
                b = vec3f(hi.xy, 0.15);
            }
        } else {
            if (i == 0) {
                let cx = mix(-0.6, 0.6, seed);
                let cz = 0.1 + depth * 0.5 + mix(-0.4, 0.5, seed2);
                a = vec3f(cx - 0.6, lo.y, cz - 0.35);
                b = vec3f(cx + 0.6, lo.y + 0.42, cz + 0.35);
            } else if (i == 1) {
                let cx = mix(hi.x * -0.3, hi.x * 0.3, seed2);
                a = vec3f(cx - 1.1, lo.y, hi.z - 0.95);
                b = vec3f(cx + 1.1, lo.y + mix(0.8, 0.9, seed), hi.z - 0.1);
            } else if (i <= 3) {
                if (roomHash(key + select(15070u, 8200u, i == 3)) <= 0.4) { continue; }
                let cx = hi.x * select(-0.82, 0.82, i == 3);
                a = vec3f(cx - 0.5, lo.y, hi.z - 0.7);
                b = vec3f(cx + 0.5, lo.y + mix(1.7, 2.3, select(seed, seed2, i == 3)), hi.z - 0.1);
            } else {
                let s = smoothstep(0.3, 1.0, select(seed, seed2, i == 5));
                let w = hi.x * (s * s);
                if (w <= 0.05) { continue; }
                a = vec3f(select(lo.x, hi.x - w, i == 5), lo.y, 0.1);
                b = vec3f(select(lo.x + w, hi.x, i == 5), hi.y, 0.22);
            }
        }
        let ta = (a - origin) / dir;
        let tb = (b - origin) / dir;
        let nearFace = min(ta, tb);
        let farFace = max(ta, tb);
        let t = max(nearFace.x, max(nearFace.y, nearFace.z));
        if (t <= 0.0 || t >= best || min(farFace.x, min(farFace.y, farFace.z)) <= t) { continue; }
        let p = origin + dir * t;
        let v = (p.y - a.y) / (b.y - a.y);
        var c: vec3f;
        var emission = 1.0;
        var darken = mix(1.0, fade, clamp((p.z - 0.1) / depth, 0.0, 1.0));
        if (shop) {
            if (i == 0) {
                c = select(paint(0x35302au), paint(0xd9d4c8u), v > 0.93);
            } else if (i <= 3) {
                c = select(paint(0xdad5cbu), goods(g), v > 0.6);
            } else if (i == 4) {
                c = mix(paint(0x4a4036u), paint(0x2c333au), seed2) * select(0.85, 1.3, v > 0.92);
            } else if (i == 5) {
                c = shelves(vec2f((p.z - a.z) / (b.z - a.z), v), 8.0, key + 91u, shelf);
            } else {
                c = mix(paint(0x4c5158u), paint(0x191b1eu), step(0.62, fract(p.y * 7.0)));
                emission = 0.0;
                darken = 0.8;
            }
        } else {
            if (i == 0) {
                c = mix(paint(0x4a3526u), paint(0x6b4a30u), seed2) * select(0.8, 1.25, v > 0.94);
            } else if (i == 1) {
                c = mix(paint(0x5a4a3au), paint(0x42566au), seed) * select(0.85, 1.12, v > 0.9);
            } else if (i <= 3) {
                c = mix(paint(0x3a2c22u), paint(0x55473au), seed) * select(0.82, 1.2, v > 0.94);
            } else {
                let pick = roomHash(key + 125490u) * 6.0;
                var colors = vec2u(0xcabfa6u, 0xd8cdb8u);
                if (pick > 1.0) { colors = vec2u(0x8a7a64u, 0x9b8c72u); }
                if (pick > 2.0) { colors = vec2u(0x706a64u, 0x837d76u); }
                if (pick > 3.0) { colors = vec2u(0x5f7079u, 0x6f818bu); }
                if (pick > 4.0) { colors = vec2u(0x6c7558u, 0x79835fu); }
                if (pick > 5.0) { colors = vec2u(0x8c5a44u, 0x9a6a52u); }
                c = mix(paint(colors.x), paint(colors.y), seed2) * mix(0.78, 1.12, fract(p.x * 2.5));
                emission = 0.2;
            }
        }
        best = t;
        result = vec4f(c * darken, emission);
    }
    let tint = mix(vec3f(1), light, lit * select(0.85, 0.6, shop));
    let gain = select(mix(1.0, 1.3, lit), mix(0.45, 1.5, lit), shop);
    return vec4f(result.rgb * tint * gain, lit * result.w);
}

fn paint(hex: u32) -> vec3f {
    let srgb = vec3f(vec3u(hex >> 16u, hex >> 8u, hex) & vec3u(255)) / 255.0;
    return select(pow(srgb * 0.9478672986 + 0.0521327014, vec3f(2.4)),
                  srgb * 0.0773993808, srgb < vec3f(0.04045));
}

fn roomRect(uv: vec2f, center: vec2f, halfSize: vec2f) -> f32 {
    let edges = smoothstep(halfSize + 0.006, halfSize - 0.006, abs(uv - center));
    return edges.x * edges.y;
}

fn roomHash(n: u32) -> f32 {
    let s = n * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return f32((w >> 22u) ^ w) * (1.0 / 4294967296.0);
}

fn goods(seed: f32) -> vec3f {
    let pick = seed * 6.0;
    if (pick > 5.0) { return paint(0x2b2830u); }
    if (pick > 4.0) { return paint(0xd6d0c4u); }
    if (pick > 3.0) { return paint(0x35578au); }
    if (pick > 2.0) { return paint(0x3d6b4fu); }
    if (pick > 1.0) { return paint(0xb2802fu); }
    return paint(0x9e3d33u);
}

fn shelves(coord: vec2f, cols: f32, key: u32, shelf: vec3f) -> vec3f {
    let p = coord * vec2f(cols, 4);
    let id = vec2u(floor(p));
    let cell = key + id.x * 197u + id.y * 4099u;
    let seed = roomHash(cell + 1u);
    let grid = fract(p);
    let item = step(0.08, grid.y) * step(grid.y, mix(0.4, 0.85, fract(seed * 5.0)))
        * step(abs(grid.x - 0.5), mix(0.26, 0.46, fract(seed * 13.0))) * step(0.15, seed);
    let stocked = mix(paint(0x211e1bu), goods(roomHash(cell)), item);
    return mix(stocked, shelf, step(grid.y, 0.08));
}
