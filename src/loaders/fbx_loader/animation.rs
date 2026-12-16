use super::{invalid, sanitize_node_name, AnimationClip, Error, Graph, Id};
use crate::animation::KeyframeTrack;
use crate::math::{Quaternion, Vector3};

const TICKS_PER_SECOND: f64 = 46_186_158_000.;

impl Graph<'_> {
    pub(super) fn animations(&self) -> Result<Vec<AnimationClip>, Error> {
        let mut animations = Vec::new();
        for (&stack, def) in &self.objects {
            if def.name != "AnimationStack" {
                continue;
            }
            let layer = self.single(stack, "AnimationLayer")?;
            let mut tracks = Vec::new();
            for id in self.children(layer, "AnimationCurveNode") {
                tracks.push(self.track(id)?);
            }
            animations.push(AnimationClip::from_tracks(def.text(1)?, tracks));
        }
        Ok(animations)
    }

    fn track(&self, id: Id) -> Result<KeyframeTrack, Error> {
        let parents = self.parents(id, "Model");
        let [model] = parents.as_slice() else {
            return Err(invalid("expected one animated model"));
        };
        let model = self.objects[model];
        let name = sanitize_node_name(model.text(1)?);
        let mut keys = None;
        let mut curves = [None; 3];
        for (child, relation) in self.children.get(&id).into_iter().flatten() {
            let axis = match *relation {
                "d|X" => 0,
                "d|Y" => 1,
                "d|Z" => 2,
                _ => return Err(invalid("unknown animation channel")),
            };
            let curve = self.objects[child];
            let times = curve.array("KeyTime")?;
            let values = curve.array("KeyValueFloat")?;
            if times.len() != values.len()
                || times.is_empty()
                || times.windows(2).any(|w| w[1] <= w[0])
            {
                return Err(invalid("invalid animation keys"));
            }
            if keys.is_some_and(|keys| keys != times) || curves[axis].is_some() {
                return Err(invalid("expected synchronized XYZ curves"));
            }
            keys = Some(times);
            curves[axis] = Some(values);
        }
        let [Some(x), Some(y), Some(z)] = curves else {
            return Err(invalid("missing animation curve"));
        };
        let times = keys.unwrap().iter().map(|t| t / TICKS_PER_SECOND).collect();
        let mut values = Vec::new();
        let kind = self.objects[&id].text(1)?;
        if kind == "R" {
            let mut previous: Option<Quaternion> = None;
            for i in 0..x.len() {
                if i > 0
                    && [x, y, z]
                        .iter()
                        .any(|axis| (axis[i] - axis[i - 1]).abs() >= 180.)
                {
                    return Err(invalid("rotation interval needs subdivision"));
                }
                let mut q = model.rotation(Vector3::new(x[i], y[i], z[i]))?;
                // Adjacent keyframes must stay on one quaternion hemisphere.
                if previous.is_some_and(|p| p.dot(&q) < 0.) {
                    q.set(-q.x, -q.y, -q.z, -q.w);
                }
                values.extend(q.to_array());
                previous = Some(q);
            }
            KeyframeTrack::quaternion(&format!("{name}.quaternion"), times, values, None)
        } else {
            let property = match kind {
                "T" => "position",
                "S" => "scale",
                _ => return Err(invalid("unsupported animation channel")),
            };
            for i in 0..x.len() {
                values.extend([x[i], y[i], z[i]]);
            }
            KeyframeTrack::vector(&format!("{name}.{property}"), times, values, None)
        }
    }
}
