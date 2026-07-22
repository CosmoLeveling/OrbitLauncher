use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::shader::ShaderRef;
use bevy::sprite_render::Material2d;

#[derive(AsBindGroup, Asset, TypePath, Debug, Clone)]
pub struct AppMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
    #[uniform(1)]
    pub planet_center: Vec2,
    #[uniform(2)]
    pub planet_radius: f32,
    #[uniform(3)]
    pub depth: f32,
    #[texture(4)]
    #[sampler(5)]
    pub icon: Handle<Image>,
}

impl Material2d for AppMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/app_clip.wgsl".into()
    }
}
