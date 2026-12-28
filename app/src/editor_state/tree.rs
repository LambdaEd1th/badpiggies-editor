use badpiggies_editor_core::domain::types::{LevelData, LevelObject, ObjectIndex};
use std::collections::BTreeSet;

struct TreeSearchContext<'a> {
    level: &'a LevelData,
    query: &'a str,
    group_label: &'a str,
    terrain_label: &'a str,
    prefab_label: &'a str,
}

impl TreeSearchContext<'_> {
    fn object_matches(&self, object: &LevelObject, index: ObjectIndex) -> bool {
        let (name, localized_kind, english_kind) = match object {
            LevelObject::Parent(parent) => (parent.name.as_str(), self.group_label, "group"),
            LevelObject::Prefab(prefab) if prefab.terrain_data.is_some() => {
                (prefab.name.as_str(), self.terrain_label, "terrain")
            }
            LevelObject::Prefab(prefab) => (prefab.name.as_str(), self.prefab_label, "prefab"),
        };

        name.to_lowercase().contains(self.query)
            || localized_kind.to_lowercase().contains(self.query)
            || english_kind.contains(self.query)
            || index.to_string().contains(self.query)
            || format!("#{index}").contains(self.query)
    }

    fn collect(
        &self,
        index: ObjectIndex,
        visible: &mut BTreeSet<ObjectIndex>,
        visiting: &mut BTreeSet<ObjectIndex>,
    ) -> bool {
        if !visiting.insert(index) {
            return false;
        }
        let Some(object) = self.level.objects.get(index) else {
            visiting.remove(&index);
            return false;
        };

        let mut matched = self.object_matches(object, index);
        if let LevelObject::Parent(parent) = object {
            for child in &parent.children {
                matched |= self.collect(*child, visible, visiting);
            }
        }
        visiting.remove(&index);
        if matched {
            visible.insert(index);
        }
        matched
    }
}

pub(crate) fn object_tree_search_matches(
    level: &LevelData,
    query: &str,
    group_label: &str,
    terrain_label: &str,
    prefab_label: &str,
) -> BTreeSet<ObjectIndex> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return BTreeSet::new();
    }

    let context = TreeSearchContext {
        level,
        query: &query,
        group_label,
        terrain_label,
        prefab_label,
    };
    let mut visible = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    for root in &level.roots {
        context.collect(*root, &mut visible, &mut visiting);
    }
    visible
}

#[cfg(test)]
mod tree_search_tests {
    use super::object_tree_search_matches;
    use badpiggies_editor_core::domain::types::{
        DataType, LevelData, LevelObject, ParentObject, PrefabInstance, Vec3,
    };
    use std::collections::BTreeSet;

    fn parent(name: &str, children: Vec<usize>) -> LevelObject {
        LevelObject::Parent(ParentObject {
            name: name.to_string(),
            position: Vec3::default(),
            children,
            parent: None,
        })
    }

    fn prefab(name: &str) -> LevelObject {
        LevelObject::Prefab(PrefabInstance {
            name: name.to_string(),
            position: Vec3::default(),
            prefab_index: 0,
            rotation: Vec3::default(),
            scale: Vec3 {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            },
            data_type: DataType::None,
            terrain_data: None,
            override_data: None,
            parent: None,
        })
    }

    fn sample_level() -> LevelData {
        LevelData {
            objects: vec![
                parent("World", vec![1, 3]),
                parent("Vehicles", vec![2]),
                prefab("King Pig"),
                prefab("Cake"),
            ],
            roots: vec![0],
        }
    }

    #[test]
    fn search_keeps_the_full_parent_path_to_matching_objects() {
        let matches =
            object_tree_search_matches(&sample_level(), "king", "Group", "Terrain", "Prefab");
        assert_eq!(matches, BTreeSet::from([0, 1, 2]));
    }

    #[test]
    fn search_matches_visible_kind_and_object_index_text() {
        let level = sample_level();
        assert_eq!(
            object_tree_search_matches(&level, "PREFAB", "Group", "Terrain", "Prefab"),
            BTreeSet::from([0, 1, 2, 3])
        );
        assert_eq!(
            object_tree_search_matches(&level, "#3", "Group", "Terrain", "Prefab"),
            BTreeSet::from([0, 3])
        );
    }

    #[test]
    fn matching_a_group_does_not_expand_unmatched_descendants() {
        let matches =
            object_tree_search_matches(&sample_level(), "vehicles", "Group", "Terrain", "Prefab");
        assert_eq!(matches, BTreeSet::from([0, 1]));
    }
}
