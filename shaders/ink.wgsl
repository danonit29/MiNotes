// MiNotes WGSL Shader: Variable-Width Anti-Aliased Ink Stroke
struct ViewportUniform {
    view_proj: mat4x4<f32>,
    dpi_scale: f32,
    _pad: vec3<f32>,
};

@group(0) @binding(0) var<uniform> u_view: ViewportUniform;

struct InkVertexInput {
    @location(0) position: vec2<f32>,
    @location(1) normal_dist: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct InkVertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) edge_dist: f32,
    @location(2) side_deriv: f32,
};

@vertex
fn vs_main(in: InkVertexInput) -> InkVertexOutput {
    var out: InkVertexOutput;
    out.clip_pos = u_view.view_proj * vec4<f32>(in.position, 0.0, 1.0);
    out.color = in.color;
    out.edge_dist = in.normal_dist.x;
    out.side_deriv = in.normal_dist.y;
    return out;
}

@fragment
fn fs_main(in: InkVertexOutput) -> @location(0) vec4<f32> {
    let deriv_aa = in.side_deriv / max(u_view.dpi_scale, 1.0);
    let aa = max(fwidth(in.edge_dist), deriv_aa);
    let alpha_mask = 1.0 - smoothstep(1.0 - aa, 1.0 + aa, abs(in.edge_dist));
    return vec4<f32>(in.color.rgb * in.color.a * alpha_mask, in.color.a * alpha_mask);
}
