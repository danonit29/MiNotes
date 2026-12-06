// MiNotes WGSL Shader: Translucent Multiply Highlighter
struct HighlighterInput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@fragment
fn fs_highlighter(in: HighlighterInput) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb * in.color.a, in.color.a);
}
