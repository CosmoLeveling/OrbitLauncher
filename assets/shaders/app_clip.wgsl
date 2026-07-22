#import bevy_sprite::mesh2d_vertex_output::VertexOutput

@group(2) @binding(0)
var<uniform> color: vec4<f32>;
@group(2) @binding(1)
var<uniform> planet_center: vec2<f32>;
@group(2) @binding(2)
var<uniform> planet_radius: f32;
@group(2) @binding(3)
var<uniform> depth: f32;
@group(2) @binding(4)
var icon_texture: texture_2d<f32>;
@group(2) @binding(5)
var icon_sampler: sampler;

@fragment
fn fragment(
    input: VertexOutput
) -> @location(0) vec4<f32> {
    let icon = textureSample(icon_texture, icon_sampler, input.uv);
    let base_color = vec4<f32>(icon.rgb, icon.a * color.a);

    let dist = distance(
        input.world_position.xy,
        planet_center
    );
    if depth < 0.0 {
        let fade = smoothstep(
            planet_radius - 30.0,
            planet_radius,
            dist
        );
        if fade < 0.01 {
            discard;
        }
        return vec4<f32>(
            base_color.rgb,
            base_color.a * fade
        );
    }
    return base_color;
}
