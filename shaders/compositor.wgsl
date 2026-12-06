// MiNotes WGSL Shader: 6-Layer Scene Compositor
@group(0) @binding(0) var layer_tex: texture_2d<f32>;
@group(0) @binding(1) var layer_sampler: sampler;

@fragment
fn fs_composite(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return textureSample(layer_tex, layer_sampler, uv);
}
