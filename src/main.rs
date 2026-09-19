mod app_material;
mod desktop_apps;
use std::process::Command;

use app_material::AppMaterial;
use desktop_apps::{DesktopApp, scan_desktop_apps};
use resvg::{tiny_skia, usvg};

use bevy::{
    a11y::AccessibilityPlugin,
    app::PanicHandlerPlugin,
    camera::CameraPlugin,
    core_pipeline::CorePipelinePlugin,
    diagnostic::FrameCountPlugin,
    gizmos::GizmoPlugin,
    input::{
        InputPlugin,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{InputDispatchPlugin, InputFocusPlugin},
    mesh::MeshPlugin,
    post_process::PostProcessPlugin,
    prelude::*,
    render::{RenderPlugin, pipelined_rendering::PipelinedRenderingPlugin},
    sprite::SpritePlugin,
    sprite_render::{Material2dPlugin, SpriteRenderPlugin},
    text::TextPlugin,
    time::TimePlugin,
    ui::UiPlugin,
    ui_render::UiRenderPlugin,
    ui_widgets::ButtonPlugin,
    window::{CompositeAlphaMode, WindowPlugin, WindowResolution},
    winit::WinitPlugin,
};

#[derive(Resource)]
struct DebugSettings {
    show_planet: bool,
}

impl DebugSettings {
    fn from_args() -> Self {
        Self {
            show_planet: std::env::args().any(|a| a == "--debug-planet"),
        }
    }
}

#[derive(Resource)]
struct PlanetMask {
    center: Vec2,
    radius: f32,
}

impl Default for PlanetMask {
    fn default() -> Self {
        Self {
            center: vec2(0.0, 0.0),
            radius: 450.0,
        }
    }
}

impl PlanetMask {
    fn from_args() -> Self {
        let mut mask = Self::default();
        let args: Vec<String> = std::env::args().collect();

        if let Some(pos) = args.iter().position(|a| a == "--planet-center") {
            if let Some(value) = args.get(pos + 1) {
                match value.split_once(',') {
                    Some((x, y)) => match (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                        (Ok(x), Ok(y)) => mask.center = Vec2::new(x, y),
                        _ => eprintln!(
                            "--planet-center expects two numbers like 50,0; got '{value}'"
                        ),
                    },
                    None => eprintln!("--planet-center expects X,Y; got '{value}'"),
                }
            }
        }

        if let Some(pos) = args.iter().position(|a| a == "--planet-radius") {
            if let Some(value) = args.get(pos + 1) {
                match value.trim().parse::<f32>() {
                    Ok(radius) => mask.radius = radius,
                    Err(_) => eprintln!("--planet-radius expects a number; got '{value}'"),
                }
            }
        }

        mask
    }
}

const ORBIT_RADIUS: f32 = 600.0;
const VISIBLE_SLOTS: usize = 9;

const CLICK_MOVE_THRESHOLD: f32 = 6.0;

const ICON_RADIUS: f32 = 40.0;

const DEPTH_EPSILON: f32 = 0.001;
const FADE_EPSILON: f32 = 0.001;

#[derive(Resource)]
struct CameraSettings {
    height: f32,
    tilt: f32,
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            height: 50.,
            tilt: -20. * std::f32::consts::PI / 180.0,
        }
    }
}

#[derive(Resource)]
struct PlanetSettings {
    radius: f32,
}

impl Default for PlanetSettings {
    fn default() -> Self {
        Self { radius: 120.0 }
    }
}

#[derive(Resource)]
struct OrbitState {
    rotation: f32,
    dragging: bool,
    last_mouse: Vec2,
    press_pos: Vec2,
    moved_since_press: f32,
}

impl Default for OrbitState {
    fn default() -> Self {
        Self {
            rotation: 0.0,
            dragging: false,
            last_mouse: Vec2::ZERO,
            press_pos: Vec2::ZERO,
            moved_since_press: 0.0,
        }
    }
}

// ---------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------

#[derive(Resource, Default)]
struct SearchState {
    active: bool,
    query: String,
}

/// Indices into `AppRegistry.apps` that match the current search query.
/// Recomputed only when the query text actually changes.
#[derive(Resource, Default)]
struct FilteredApps {
    indices: Vec<usize>,
    last_query: String,
}

#[derive(Component)]
struct SearchLabel;

fn toggle_search(mut search: ResMut<SearchState>, keys: Res<ButtonInput<KeyCode>>) {
    if !search.active && keys.just_pressed(KeyCode::Slash) {
        search.active = true;
        return;
    }

    if search.active && keys.just_pressed(KeyCode::Escape) {
        if search.query.is_empty() {
            search.active = false;
        } else {
            search.query.clear();
        }
    }

    if search.active && keys.just_pressed(KeyCode::Enter) {
        // Leave the query in place but drop out of text-capture mode
        // so the orbit reclaims arrow/space input if you bind any later.
        search.active = false;
    }
}

fn handle_search_text(mut evr_kbd: MessageReader<KeyboardInput>, mut search: ResMut<SearchState>) {
    if !search.active {
        return;
    }

    for ev in evr_kbd.read() {
        if !ev.state.is_pressed() {
            continue;
        }

        match &ev.logical_key {
            Key::Character(c) => {
                // Ignore control characters
                if !c.chars().any(|ch| ch.is_control()) {
                    search.query.push_str(c);
                }
            }
            Key::Backspace => {
                search.query.pop();
            }
            _ => {}
        }
    }
}

fn update_filtered_apps(
    apps: Res<AppRegistry>,
    mut filtered: ResMut<FilteredApps>,
    search: Res<SearchState>,
) {
    if search.query == filtered.last_query {
        return;
    }

    filtered.indices.clear();

    if search.query.is_empty() {
        filtered.indices = (0..apps.apps.len()).collect();
    } else {
        let q = search.query.to_lowercase();

        for (i, app) in apps.apps.iter().enumerate() {
            if app.name.to_lowercase().contains(&q) {
                filtered.indices.push(i);
            }
        }
    }

    filtered.last_query = search.query.clone();
}
fn update_search_label(search: Res<SearchState>, mut query: Query<&mut Text, With<SearchLabel>>) {
    if !search.is_changed() {
        return;
    }

    let Ok(mut text) = query.single_mut() else {
        return;
    };
    if search.active {
        text.0 = format!("/{}", search.query);
    } else if !search.query.is_empty() {
        text.0 = format!("Search: {}", search.query);
    } else {
        text.0.clear();
    }
}

// ---------------------------------------------------------------------

struct AppEntry {
    name: String,
    desktop_id: String,
    exec_args: Vec<String>,
    icon: Handle<Image>,
}

#[derive(Resource)]
struct AppRegistry {
    apps: Vec<AppEntry>,
}

#[derive(Component)]
struct OrbitItem {
    slot: usize,
    /// slot / VISIBLE_SLOTS, precomputed once at spawn instead of
    /// divided every frame in update_orbit.
    t: f32,
}

/// Written fresh each frame by `update_orbit` so `handle_click` can
/// hit-test without redoing the angle/lap math.
#[derive(Component, Default)]
struct OrbitVisual {
    app_index: usize,
    depth: f32,
    fade: f32,
    visible: bool,
    // Last values actually pushed to the GPU material, so we can skip
    // redundant Assets<AppMaterial>::get_mut() calls (see DEPTH_EPSILON).
    last_written_index: Option<usize>,
    last_written_depth: f32,
    last_written_fade: f32,
}

/// This plugin group will add all the default plugins for a *Bevy* application:

fn main() {
    eprintln!("========== ORBIT ENVIRONMENT ==========");

    for key in [
        "XDG_SESSION_TYPE",
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "XDG_RUNTIME_DIR",
        "WAYLAND_DISPLAY",
        "DISPLAY",
        "DBUS_SESSION_BUS_ADDRESS",
        "XDG_DATA_DIRS",
        "PATH",
    ] {
        eprintln!(
            "{}={}",
            key,
            std::env::var(key).unwrap_or_else(|_| "<MISSING>".into())
        );
    }

    eprintln!("=======================================");

    App::new()
        .add_plugins((
            PanicHandlerPlugin,
            AssetPlugin {
                file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/assets").into(),
                ..default()
            },
            InputPlugin,
            InputFocusPlugin,
            InputDispatchPlugin,
            DefaultPickingPlugins,
            TransformPlugin,
            TaskPoolPlugin::default(),
            FrameCountPlugin,
            TimePlugin,
            WindowPlugin {
                primary_window: Some(Window {
                    title: "Orbit Launcher".into(),
                    name: Some("orbit-launcher".into()), // this becomes the Wayland app-id
                    transparent: true,
                    decorations: false,

                    #[cfg(target_os = "linux")]
                    composite_alpha_mode: CompositeAlphaMode::PreMultiplied,
                    focused: true,
                    resizable: false,
                    visible: true,
                    window_mode: WindowMode::BorderlessFullscreen..default(),
                }),
                ..default()
            },
            AccessibilityPlugin,
            WinitPlugin::default(),
            RenderPlugin::default(),
        ))
        .add_plugins((
            ImagePlugin::default(),
            MeshPlugin,
            CameraPlugin,
            PipelinedRenderingPlugin,
            CorePipelinePlugin,
            PostProcessPlugin,
            SpritePlugin,
            SpriteRenderPlugin,
            TextPlugin,
            UiPlugin,
            UiRenderPlugin,
            ButtonPlugin,
            Material2dPlugin::<AppMaterial>::default(),
            GizmoPlugin,
        ))
        .insert_resource(ClearColor(Color::NONE))
        .insert_resource(OrbitState::default())
        .insert_resource(CameraSettings::default())
        .insert_resource(PlanetSettings::default())
        .insert_resource(PlanetMask::from_args())
        .insert_resource(DebugSettings::from_args())
        .insert_resource(SearchState::default())
        .insert_resource(FilteredApps::default())
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                toggle_search,
                handle_search_text,
                update_filtered_apps,
                update_search_label,
                drag_orbit,
                update_orbit,
                handle_click,
                draw_debug_planet,
            ),
        )
        .run();
}

fn draw_debug_planet(mut gizmos: Gizmos, debug: Res<DebugSettings>, planet: Res<PlanetMask>) {
    if !debug.show_planet {
        return;
    }

    gizmos.circle_2d(planet.center, planet.radius, Color::srgb(1.0, 0.2, 0.2));

    gizmos.circle_2d(
        planet.center,
        planet.radius - 30.0,
        Color::srgb(1.0, 1.0, 0.2),
    );

    gizmos.cross_2d(planet.center, 10.0, Color::srgb(0.2, 1.0, 0.2));
}

fn load_icon(app: &DesktopApp, images: &mut Assets<Image>) -> Handle<Image> {
    let Some(path) = app.icon_path.as_ref() else {
        return Handle::default();
    };

    let is_svg = path
        .extension()
        .map(|ext| ext.eq_ignore_ascii_case("svg"))
        .unwrap_or(false);

    let bevy_image = if is_svg {
        load_svg_icon(path, 128) // rasterize at 128x128 (or whatever your slot size needs)
    } else {
        image::open(path).ok().map(|dyn_img| {
            Image::from_dynamic(dyn_img, true, bevy::asset::RenderAssetUsages::default())
        })
    };

    bevy_image.map(|img| images.add(img)).unwrap_or_default()
}

fn load_svg_icon(path: &std::path::Path, size: u32) -> Option<Image> {
    let svg_data = std::fs::read(path).ok()?;

    let opt = usvg::Options::default();
    let tree = usvg::Tree::from_data(&svg_data, &opt).ok()?;

    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;

    let tree_size = tree.size();
    let scale = (size as f32 / tree_size.width()).min(size as f32 / tree_size.height());
    let transform = tiny_skia::Transform::from_scale(scale, scale);

    resvg::render(&tree, transform, &mut pixmap.as_mut());

    Some(Image::new(
        bevy::render::render_resource::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        pixmap.data().to_vec(), // already RGBA8, premultiplied alpha
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    ))
}

#[derive(Component)]
struct OrbitLabel(Entity);

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<AppMaterial>>,
    mut images: ResMut<Assets<Image>>,
    camera: Res<CameraSettings>,
    planet: Res<PlanetSettings>,
) {
    commands.spawn((
        Camera2d,
        Transform::from_xyz(0.0, camera.height, 0.0)
            .with_rotation(Quat::from_rotation_z(camera.tilt)),
    ));

    let scanned = scan_desktop_apps(64);

    let apps: Vec<AppEntry> = scanned
        .iter()
        .map(|app| AppEntry {
            name: app.name.clone(),
            desktop_id: app.desktop_id.clone(),
            exec_args: app.exec_args.clone(),
            icon: load_icon(app, &mut images),
        })
        .collect();

    if apps.is_empty() {
        eprintln!("No desktop applications were found.");

        commands.insert_resource(AppRegistry { apps });

        commands.spawn((
            Text2d::new("No applications found"),
            TextFont {
                font_size: FontSize::Px(24.0),
                font: FontSource::UiMonospace,
                ..default()
            },
            TextColor(Color::WHITE),
            TextLayout::justify(Justify::Center),
            Transform::from_xyz(0.0, 0.0, 0.1),
        ));

        return;
    }

    let total = apps.len();

    for slot in 0..VISIBLE_SLOTS {
        let app_index = slot % total;

        let label = commands
            .spawn((
                Text2d::new(apps[app_index].name.clone()),
                TextFont {
                    font_size: FontSize::Px(16.),
                    font: FontSource::UiMonospace,
                    ..default()
                },
                TextColor(Color::WHITE),
                TextLayout::justify(Justify::Center),
                Transform::from_xyz(0.0, -55.0, 0.1),
            ))
            .id();

        let icon = commands
            .spawn((
                Mesh2d(meshes.add(Circle::new(ICON_RADIUS))),
                MeshMaterial2d(materials.add(AppMaterial {
                    color: LinearRgba::WHITE,
                    planet_center: Vec2::ZERO,
                    planet_radius: planet.radius,
                    depth: 0.0,
                    icon: apps[app_index].icon.clone(),
                })),
                OrbitItem {
                    slot,
                    t: slot as f32 / VISIBLE_SLOTS as f32,
                },
                OrbitVisual::default(),
                OrbitLabel(label),
                Transform::default(),
            ))
            .id();

        commands.entity(icon).add_child(label);
    }

    commands.insert_resource(AppRegistry { apps });

    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(20.),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Percent(0.5),
            left: Val::Percent(0.5),
            right: Val::Percent(0.5),
            justify_self: JustifySelf::Center,
            ..default()
        },
        SearchLabel,
    ));
}

fn drag_orbit(
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    mut state: ResMut<OrbitState>,
    search: Res<SearchState>,
) {
    if search.active {
        return;
    }

    let Some(mouse) = window.cursor_position() else {
        return;
    };

    if buttons.just_pressed(MouseButton::Left) {
        state.dragging = true;
        state.last_mouse = mouse;
        state.press_pos = mouse;
        state.moved_since_press = 0.0;
    }

    if buttons.just_released(MouseButton::Left) {
        state.dragging = false;
    }

    if state.dragging {
        let delta = mouse - state.last_mouse;
        state.rotation -= delta.x * 0.005;
        state.last_mouse = mouse;
        state.moved_since_press = (mouse - state.press_pos).length();
    }
}
fn update_orbit(
    state: Res<OrbitState>,
    mut query: Query<(
        &OrbitItem,
        &mut Transform,
        &mut OrbitVisual,
        &OrbitLabel,
        &MeshMaterial2d<AppMaterial>,
    )>,
    mut label_query: Query<(&mut Text2d, &mut TextColor)>,
    mut materials: ResMut<Assets<AppMaterial>>,
    planet: Res<PlanetMask>,
    registry: Res<AppRegistry>,
    filtered: Res<FilteredApps>,
    search: Res<SearchState>,
) {
    let use_filtered = !search.query.is_empty();
    let total = if use_filtered {
        filtered.indices.len()
    } else {
        registry.apps.len()
    };

    if total == 0 {
        return;
    }

    for (item, mut transform, mut visual, label, material) in &mut query {
        let raw_angle = item.t * std::f32::consts::TAU + state.rotation;

        let lap = ((raw_angle - std::f32::consts::PI) / std::f32::consts::TAU).floor() as i64;
        let logical_index = item.slot as i64 + lap * VISIBLE_SLOTS as i64;
        let local_index = logical_index.rem_euclid(total as i64) as usize;
        let app_index = if use_filtered {
            filtered.indices[local_index]
        } else {
            local_index
        };

        let x = planet.center.x + raw_angle.sin() * ORBIT_RADIUS;
        let y = planet.center.y - raw_angle.cos() * ORBIT_RADIUS * 0.35;
        let depth = raw_angle.cos();

        transform.translation = Vec3::new(x, y, 0.0);

        let scale = 0.35 + ((depth + 1.0) / 2.0) * 0.65;
        transform.scale = Vec3::splat(scale);

        let dist = Vec2::new(x, y).distance(planet.center);
        let fade = if depth < 0.0 {
            ((dist - (planet.radius - 30.0)) / 30.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        visual.app_index = app_index;
        visual.depth = depth;
        visual.fade = fade;
        visual.visible = fade > 0.01;
        let index_changed = visual.last_written_index != Some(app_index);
        let depth_changed = (visual.last_written_depth - depth).abs() > DEPTH_EPSILON;
        let fade_changed = (visual.last_written_fade - fade).abs() > FADE_EPSILON;

        if index_changed || depth_changed || fade_changed {
            if let Some(mut mat) = materials.get_mut(&material.0) {
                mat.depth = depth;
                mat.planet_center = planet.center;
                mat.planet_radius = planet.radius;
                if index_changed {
                    mat.icon = registry.apps[app_index].icon.clone();
                }
            }
            visual.last_written_index = Some(app_index);
            visual.last_written_depth = depth;
            visual.last_written_fade = fade;
        }

        if let Ok((mut text, mut color)) = label_query.get_mut(label.0) {
            let name = &registry.apps[app_index].name;
            if &text.0 != name {
                text.0 = name.clone();
            }
            color.0 = color.0.with_alpha(fade);
        }
    }
}

// Ensure you have logging macros imported (e.g., use bevy::log::{info, warn};)

fn handle_click(
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    camera_query: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    state: Res<OrbitState>,
    search: Res<SearchState>,
    query: Query<(&Transform, &OrbitVisual)>,
    registry: Res<AppRegistry>,
    mut exit: MessageWriter<AppExit>,
) {
    if search.active {
        return;
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    if state.moved_since_press > CLICK_MOVE_THRESHOLD {
        return;
    }

    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera_query.single() else {
        return;
    };
    let Ok(world_pos) = camera.viewport_to_world_2d(camera_transform, cursor) else {
        return;
    };

    let mut best: Option<(f32, usize)> = None;

    for (transform, visual) in &query {
        if !visual.visible {
            continue;
        }
        let radius = ICON_RADIUS * transform.scale.x;
        let center = transform.translation.truncate();
        if world_pos.distance(center) > radius {
            continue;
        }
        if best.map_or(true, |(d, _)| visual.depth > d) {
            best = Some((visual.depth, visual.app_index));
        }
    }

    let Some((_, app_index)) = best else {
        return;
    };
    let Some(app) = registry.apps.get(app_index) else {
        return;
    };
    #[cfg(target_os = "linux")]
    {
        match launch_app(app) {
            Ok(_) => {
                info!("Launched {} via desktop entry", app.name);
                exit.write(AppExit::Success);
            }
            Err(e) => {
                warn!("Failed to launch {} via desktop entry: {}", app.name, e);
            }
        }

        return;
    }

    #[cfg(target_os = "windows")]
    {
        let Some((program, args)) = app.exec_args.split_first() else {
            return;
        };

        let mut cmd = Command::new("cmd");
        cmd.arg("/C").arg(program).args(args);

        match cmd.spawn() {
            Ok(_) => {
                info!("Launched {}", app.name);
                exit.write(AppExit::Success);
            }
            Err(e) => {
                warn!("Failed to launch {}: {}", app.name, e);
            }
        }

        return;
    }

    #[cfg(target_os = "macos")]
    {
        let Some((program, args)) = app.exec_args.split_first() else {
            return;
        };

        let mut cmd = Command::new("open");
        cmd.arg("-a").arg(program).args(args);

        match cmd.spawn() {
            Ok(_) => {
                info!("Launched {}", app.name);
                exit.write(AppExit::Success);
            }
            Err(e) => {
                warn!("Failed to launch {}: {}", app.name, e);
            }
        }
    }
}
#[cfg(target_os = "linux")]
fn launch_app(app: &AppEntry) -> std::io::Result<()> {
    Command::new("gtk-launch").arg(&app.desktop_id).spawn()?;

    Ok(())
}
