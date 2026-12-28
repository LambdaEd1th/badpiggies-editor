//! `CameraPreview` MonoBehaviour. C# source: `Assets/Scripts/Assembly-CSharp/CameraPreview.cs`.
//!
//! Authored camera tours live on CameraSystem / GameCamera. Other levels
//! derive their default tour from the goal, level bounds and build area.

use crate::domain::types::{LevelData, LevelObject, Vec2};
use crate::unity_component_boilerplate;
use crate::unity_runtime::components::UnityComponent;
use crate::unity_runtime::scene::{Scene, SceneValue};

/// One Catmull-Rom control point on the camera preview route.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraControlPoint {
    /// World-space XY position of the camera.
    pub position: [f32; 2],
    /// Orthographic half-size (zoom) at this point.
    pub zoom: f32,
}

impl CameraControlPoint {
    pub fn center(self) -> Vec2 {
        let [x, y] = self.position;
        Vec2 { x, y }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CameraPreview {
    /// Serialised control points (`m_controlPoints`).
    /// Empty for levels where the route is built dynamically at runtime.
    pub control_points: Vec<CameraControlPoint>,
    /// Total preview animation time in seconds (`m_animationTime`).
    pub animation_time: f32,
    pub easing: i32,
    pub extra: Vec<(String, SceneValue)>,
}

impl CameraPreview {
    pub fn from_level(level: &LevelData) -> Option<Self> {
        let prefab = level.objects.iter().find_map(|object| match object {
            LevelObject::Prefab(p) if p.name == "CameraSystem" => Some(p),
            _ => None,
        })?;
        let (scene, root) = Scene::from_override_text(&prefab.override_data.as_ref()?.raw_text)?;
        let owner = scene.find_child(root, "GameCamera").unwrap_or(root);
        let (_, preview) = scene
            .get_component_of::<Self>(owner)
            .or_else(|| scene.get_component_of::<Self>(root))?;
        Some(preview.clone())
    }

    pub fn duration(&self) -> f32 {
        if self.animation_time.is_finite() && self.animation_time > 0.0 {
            self.animation_time
        } else {
            4.0
        }
    }

    pub fn time_at(&self, index: usize) -> f32 {
        self.duration() * index as f32 / self.control_points.len().saturating_sub(1).max(1) as f32
    }

    /// The game pads the two endpoints and divides the duration equally
    /// between segments. Position and orthographic size use the same spline.
    pub fn sample(&self, seconds: f32) -> Option<CameraControlPoint> {
        let points = &self.control_points;
        if points.len() < 2 || seconds <= 0.0 {
            return points.first().copied();
        }
        if seconds >= self.duration() {
            return points.last().copied();
        }
        let progress = seconds / self.duration() * (points.len() - 1) as f32;
        let i = (progress as usize).min(points.len() - 2);
        let t = progress - i as f32;
        let t = match self.easing {
            1 => t * t,
            2 => t * (2.0 - t),
            3 if t < 0.5 => 2.0 * t * t,
            3 => 1.0 - 2.0 * (1.0 - t).powi(2),
            _ => t,
        };
        let interpolate = |get: fn(CameraControlPoint) -> f32| {
            let a = get(points[i.saturating_sub(1)]);
            let b = get(points[i]);
            let c = get(points[i + 1]);
            let d = get(points[(i + 2).min(points.len() - 1)]);
            b + 0.5
                * t
                * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        };
        Some(CameraControlPoint {
            position: [
                interpolate(|p| p.position[0]),
                interpolate(|p| p.position[1]),
            ],
            zoom: interpolate(|p| p.zoom).max(0.01),
        })
    }
}

impl UnityComponent for CameraPreview {
    fn component_suffix(&self) -> &str {
        "CameraPreview"
    }

    fn set_field(&mut self, _scene: &mut Scene, name: &str, value: SceneValue) -> bool {
        match (name, value) {
            ("m_easing", SceneValue::Enum(v) | SceneValue::Integer(v)) => {
                self.easing = v;
                true
            }
            ("m_animationTime", SceneValue::Float(v)) => {
                self.animation_time = v;
                true
            }
            ("m_controlPoints", SceneValue::Generic(entries)) => {
                self.control_points = decode_control_points(&entries);
                true
            }
            _ => false,
        }
    }

    fn extra_mut(&mut self) -> &mut Vec<(String, SceneValue)> {
        &mut self.extra
    }

    fn extra(&self) -> &[(String, SceneValue)] {
        &self.extra
    }

    unity_component_boilerplate!();
}

/// Decode the array-of-generic shape used by `m_controlPoints`:
/// ```text
/// Array m_controlPoints
///     ArraySize size = N
///     Element 0
///         Generic data
///         Vector2 position
///             Float x = …
///             Float y = …
///         Float zoom = …
///     Element 1
///         …
/// ```
///
/// The host wraps this as:
/// `Generic([("size", Integer(N)), ("0", Generic([("position", Vector2), ("zoom", Float)])), …])`
fn decode_control_points(entries: &[(String, SceneValue)]) -> Vec<CameraControlPoint> {
    let mut indexed: Vec<(usize, CameraControlPoint)> = Vec::new();

    for (name, value) in entries {
        let Ok(idx) = name.parse::<usize>() else {
            continue;
        };

        // Each element value is Generic([("position", Vector2), ("zoom", Float)])
        // (the "Generic data" name is consumed by the array reader; children
        // are directly in the element value — no extra "data" wrapper).
        let SceneValue::Generic(data) = value else {
            continue;
        };

        let mut pt = CameraControlPoint::default();
        for (field, fval) in data {
            match (field.as_str(), fval) {
                ("position", SceneValue::Vector2(p)) => {
                    pt.position = [p.x, p.y];
                }
                ("zoom", SceneValue::Float(z)) => {
                    pt.zoom = *z;
                }
                _ => {}
            }
        }
        indexed.push((idx, pt));
    }

    indexed.sort_by_key(|(i, _)| *i);
    indexed.into_iter().map(|(_, pt)| pt).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unity_runtime::scene::Scene;

    const OVERRIDE: &str = concat!(
        "GameObject GameCamera\n",
        "\tComponent CameraPreview\n",
        "\t\tFloat m_animationTime = 6\n",
        "\t\tArray m_controlPoints\n",
        "\t\t\tArraySize size = 3\n",
        "\t\t\tElement 0\n",
        "\t\t\t\tGeneric data\n",
        "\t\t\t\t\tVector2 position\n",
        "\t\t\t\t\t\tFloat x = -60\n",
        "\t\t\t\t\t\tFloat y = 50\n",
        "\t\t\t\t\tFloat zoom = 20\n",
        "\t\t\tElement 1\n",
        "\t\t\t\tGeneric data\n",
        "\t\t\t\t\tVector2 position\n",
        "\t\t\t\t\t\tFloat x = 40\n",
        "\t\t\t\t\t\tFloat y = 10\n",
        "\t\t\t\t\tFloat zoom = 15\n",
        "\t\t\tElement 2\n",
        "\t\t\t\tGeneric data\n",
        "\t\t\t\t\tVector2 position\n",
        "\t\t\t\t\t\tFloat x = -20\n",
        "\t\t\t\t\t\tFloat y = 60\n",
        "\t\t\t\t\tFloat zoom = 5\n",
    );

    #[test]
    fn parses_camera_preview_control_points() {
        let (scene, root) = Scene::from_override_text(OVERRIDE).expect("override parses");
        let (_, cp) = scene
            .get_component_of::<CameraPreview>(root)
            .expect("CameraPreview attached");

        assert_eq!(cp.animation_time, 6.0);
        assert_eq!(cp.control_points.len(), 3);

        assert_eq!(cp.control_points[0].position, [-60.0, 50.0]);
        assert!((cp.control_points[0].zoom - 20.0).abs() < 1e-4);

        assert_eq!(cp.control_points[1].position, [40.0, 10.0]);
        assert!((cp.control_points[1].zoom - 15.0).abs() < 1e-4);

        assert_eq!(cp.control_points[2].position, [-20.0, 60.0]);
        assert!((cp.control_points[2].zoom - 5.0).abs() < 1e-4);
        assert_eq!(cp.sample(-1.), Some(cp.control_points[0]));
        assert_eq!(cp.sample(3.), Some(cp.control_points[1]));
        assert_eq!(cp.sample(7.), Some(cp.control_points[2]));
        assert_eq!(cp.time_at(1), 3.);
        let midway = cp.sample(1.5).unwrap();
        assert_eq!(midway.position, [-6.25, 26.875]);
        assert_eq!(midway.zoom, 18.125);
        let mut eased = cp.clone();
        eased.easing = 1;
        assert_eq!(eased.sample(1.5), cp.sample(0.75));
    }
}
