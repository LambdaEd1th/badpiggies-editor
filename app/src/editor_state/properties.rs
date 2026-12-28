use super::EditorState;
use badpiggies_editor_core::data::goal_animation::{GoalAnimationState, set_goal_animation_state};
use badpiggies_editor_core::domain::prefab_override::{
    OverrideNode, parse_override_text, serialize_override_tree,
};
use badpiggies_editor_core::domain::types::{
    DataType, LevelObject, PrefabOverrideData, TerrainData,
};

pub(crate) fn update_goal_animation(state: &mut EditorState, index: usize, value: &str) {
    let animation = if value == "vanishing" {
        GoalAnimationState::Vanishing
    } else {
        GoalAnimationState::Idle
    };
    state.mutate_level(|level| {
        let Some(LevelObject::Prefab(prefab)) = level.objects.get_mut(index) else {
            return;
        };
        let overrides = prefab
            .override_data
            .get_or_insert_with(|| PrefabOverrideData {
                raw_text: format!("GameObject {}\n", prefab.name),
                raw_bytes: Vec::new(),
            });
        set_goal_animation_state(&mut overrides.raw_text, animation);
        overrides.raw_bytes = overrides.raw_text.as_bytes().to_vec();
        prefab.data_type = DataType::PrefabOverrides;
        prefab.terrain_data = None;
    });
}

fn mutate_terrain(state: &mut EditorState, index: usize, update: impl FnOnce(&mut TerrainData)) {
    state.mutate_level(|level| {
        let Some(LevelObject::Prefab(prefab)) = level.objects.get_mut(index) else {
            return;
        };
        if let Some(terrain) = prefab.terrain_data.as_mut() {
            update(terrain);
        }
    });
}

pub(crate) fn update_terrain_bool(
    state: &mut EditorState,
    index: usize,
    field: &'static str,
    value: bool,
) {
    mutate_terrain(state, index, |terrain| {
        if field == "collider" {
            terrain.has_collider = value;
        }
    });
}

pub(crate) fn update_terrain_closed(state: &mut EditorState, index: usize, closed: bool) {
    mutate_terrain(state, index, |terrain| {
        let mut nodes = badpiggies_editor_core::domain::terrain_gen::extract_curve_nodes(terrain);
        let is_closed = badpiggies_editor_core::domain::terrain_gen::is_closed_loop(&nodes);
        if closed && !is_closed && nodes.len() >= 2 {
            nodes.push(nodes[0].clone());
        } else if !closed && is_closed && nodes.len() >= 3 {
            nodes.pop();
        }
        badpiggies_editor_core::domain::terrain_gen::regenerate_terrain(terrain, &nodes);
    });
}

pub(crate) fn update_terrain_color(state: &mut EditorState, index: usize, value: &str) {
    let Some(hex) = value.strip_prefix('#') else {
        return;
    };
    let Ok(rgb) = u32::from_str_radix(hex, 16) else {
        return;
    };
    mutate_terrain(state, index, |terrain| {
        terrain.fill_color.r = ((rgb >> 16) & 0xff) as f32 / 255.0;
        terrain.fill_color.g = ((rgb >> 8) & 0xff) as f32 / 255.0;
        terrain.fill_color.b = (rgb & 0xff) as f32 / 255.0;
    });
}

pub(crate) fn update_terrain_alpha(state: &mut EditorState, index: usize, value: f32) {
    mutate_terrain(state, index, |terrain| {
        terrain.fill_color.a = value.clamp(0.0, 1.0);
    });
}

pub(crate) fn update_terrain_number(
    state: &mut EditorState,
    index: usize,
    field: &'static str,
    value: f32,
) {
    mutate_terrain(state, index, |terrain| match field {
        "texture" => terrain.fill_texture_index = value.round() as i32,
        "offset_x" => terrain.fill_texture_tile_offset_x = value,
        _ => terrain.fill_texture_tile_offset_y = value,
    });
}

pub(crate) fn update_curve_texture(
    state: &mut EditorState,
    index: usize,
    texture_index: usize,
    field: &'static str,
    value: f32,
) {
    mutate_terrain(state, index, |terrain| {
        let Some(texture) = terrain.curve_textures.get_mut(texture_index) else {
            return;
        };
        if field == "width" {
            texture.size.y = value.clamp(0.01, 5.0);
            let nodes = badpiggies_editor_core::domain::terrain_gen::extract_curve_nodes(terrain);
            badpiggies_editor_core::domain::terrain_gen::regenerate_terrain(terrain, &nodes);
        } else {
            texture.fade_threshold = value.clamp(0.0, 1.0);
        }
    });
}

pub(crate) fn update_override_raw(state: &mut EditorState, index: usize, raw_text: String) {
    state.mutate_level(|level| {
        let Some(LevelObject::Prefab(prefab)) = level.objects.get_mut(index) else {
            return;
        };
        prefab.override_data = Some(PrefabOverrideData {
            raw_bytes: raw_text.as_bytes().to_vec(),
            raw_text,
        });
        prefab.data_type = DataType::PrefabOverrides;
        prefab.terrain_data = None;
    });
}

fn mutate_override_tree(
    state: &mut EditorState,
    index: usize,
    update: impl FnOnce(&mut Vec<OverrideNode>),
) {
    state.mutate_level(|level| {
        let Some(LevelObject::Prefab(prefab)) = level.objects.get_mut(index) else {
            return;
        };
        let mut nodes = prefab
            .override_data
            .as_ref()
            .map(|data| parse_override_text(&data.raw_text))
            .unwrap_or_default();
        update(&mut nodes);
        let raw_text = serialize_override_tree(&nodes);
        prefab.override_data = Some(PrefabOverrideData {
            raw_bytes: raw_text.as_bytes().to_vec(),
            raw_text,
        });
        prefab.data_type = DataType::PrefabOverrides;
        prefab.terrain_data = None;
    });
}

fn override_node_mut<'a>(
    nodes: &'a mut [OverrideNode],
    path: &[usize],
) -> Option<&'a mut OverrideNode> {
    let (first, rest) = path.split_first()?;
    let node = nodes.get_mut(*first)?;
    if rest.is_empty() {
        Some(node)
    } else {
        override_node_mut(&mut node.children, rest)
    }
}

fn override_children_mut<'a>(
    nodes: &'a mut Vec<OverrideNode>,
    parent_path: &[usize],
) -> Option<&'a mut Vec<OverrideNode>> {
    if parent_path.is_empty() {
        Some(nodes)
    } else {
        Some(&mut override_node_mut(nodes, parent_path)?.children)
    }
}

pub(crate) fn update_override_node(
    state: &mut EditorState,
    index: usize,
    path: &[usize],
    name: Option<String>,
    value: Option<String>,
) {
    let path = path.to_vec();
    mutate_override_tree(state, index, |nodes| {
        if let Some(node) = override_node_mut(nodes, &path) {
            if let Some(name) = name {
                node.name = name;
            }
            if let Some(value) = value {
                node.value = Some(value);
            }
        }
    });
}

pub(crate) fn delete_override_node(state: &mut EditorState, index: usize, path: &[usize]) {
    let mut parent = path.to_vec();
    let Some(node_index) = parent.pop() else {
        return;
    };
    mutate_override_tree(state, index, |nodes| {
        if let Some(children) = override_children_mut(nodes, &parent)
            && node_index < children.len()
        {
            children.remove(node_index);
        }
    });
}

pub(crate) fn add_override_root(state: &mut EditorState, index: usize) {
    mutate_override_tree(state, index, |nodes| {
        nodes.push(new_override_field());
    });
}

pub(crate) fn add_override_child(state: &mut EditorState, index: usize, path: &[usize]) {
    let path = path.to_vec();
    mutate_override_tree(state, index, |nodes| {
        if let Some(node) = override_node_mut(nodes, &path) {
            node.children.push(new_override_field());
        }
    });
}

fn new_override_field() -> OverrideNode {
    OverrideNode {
        node_type: "String".to_string(),
        name: "field".to_string(),
        value: Some(String::new()),
        children: Vec::new(),
    }
}
