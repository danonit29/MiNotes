// MiNotes WGSL Shader: Procedural Paper Templates (Blank, Ruled, Grid, Dotted, Cornell, Music)
struct PaperUniform {
    page_size: vec2<f32>,
    line_spacing: f32,
    template_kind: u32,
    paper_color: vec4<f32>,
    line_color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_paper: PaperUniform;

@fragment
fn fs_paper(@location(0) page_pt: vec2<f32>) -> @location(0) vec4<f32> {
    var out_color = u_paper.paper_color;
    let spacing = max(u_paper.line_spacing, 8.0);
    if (u_paper.template_kind == 1u) {
        let mod_y = abs(fract(page_pt.y / spacing) - 0.5) * spacing;
        if (mod_y < 0.75) {
            out_color = mix(out_color, u_paper.line_color, u_paper.line_color.a);
        }
    } else if (u_paper.template_kind == 2u) {
        let mx = abs(fract(page_pt.x / spacing) - 0.5) * spacing;
        let my = abs(fract(page_pt.y / spacing) - 0.5) * spacing;
        if (mx < 0.65 || my < 0.65) {
            out_color = mix(out_color, u_paper.line_color, u_paper.line_color.a);
        }
    }
    return out_color;
}
