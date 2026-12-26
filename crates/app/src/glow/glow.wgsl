// にじむ光の粒。粒 1 つを、四角 1 枚（三角の帯 4 点）に描き、真ん中から縁へ向けて明るさを落とす。
// 写す先には足して重ねる（重なった所ほど明るい）。場所と大きさは、描く枠の左上を原点にした画面の点の数。

struct Frame {
    // 描く枠の大きさ（画面の点の数）。
    size: vec2<f32>,
    pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

struct Spark {
    // xy: 真ん中、z: 半径、w: 強さ。
    @location(0) place: vec4<f32>,
    @location(1) color: vec4<f32>,
}

struct Lit {
    @builtin(position) position: vec4<f32>,
    // 粒の真ん中からの離れ（縁が 1）。
    @location(0) offset: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) strength: f32,
}

@vertex
fn spark_vs(@builtin(vertex_index) index: u32, spark: Spark) -> Lit {
    // 4 点: (-1,-1)・(1,-1)・(-1,1)・(1,1)。
    let corner = vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u)) * 2.0 - 1.0;
    let at = spark.place.xy + corner * spark.place.z;
    // 枠の左上が (-1, 1)、右下が (1, -1)。
    let clip = vec2<f32>(at.x / frame.size.x * 2.0 - 1.0, 1.0 - at.y / frame.size.y * 2.0);
    var lit: Lit;
    lit.position = vec4<f32>(clip, 0.0, 1.0);
    lit.offset = corner;
    lit.color = spark.color.rgb;
    lit.strength = spark.place.w;
    return lit;
}

@fragment
fn spark_fs(lit: Lit) -> @location(0) vec4<f32> {
    let far = dot(lit.offset, lit.offset);
    // 真ん中が明るく、縁（far = 1）で 0 になる。
    let fall = exp(-4.0 * far) * max(1.0 - far, 0.0);
    return vec4<f32>(lit.color * fall * lit.strength, 0.0);
}
