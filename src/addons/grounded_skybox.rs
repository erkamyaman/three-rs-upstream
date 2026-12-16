//! Port of `three.js/examples/jsm/tsl/utils/GroundedSkybox.js`.

use crate::nodes::tsl::{camera_position, position_world, to_const, vec3};
use crate::nodes::NodeRef;

/// `getGroundProjectedNormal( radius, height )`. Intersect the view ray
/// with a sphere centred one camera height above the ground. Use the
/// nearer ground disk hit for downward rays that fall inside its radius.
/// Feed the resulting direction to `cube_texture`.
pub fn get_ground_projected_normal(radius: NodeRef, height: NodeRef) -> NodeRef {
    let up = vec3(0., 1., 0.);
    let ray = to_const(None, position_world().sub(camera_position()).normalize());
    let origin = to_const(None, camera_position().sub(up.mul(height)));
    let radius2 = to_const(None, radius.mul(radius.clone()));
    let b = to_const(None, origin.dot(ray.clone()));
    let c = origin.dot(origin.clone()).sub(radius2.clone());
    let h = to_const(None, b.mul(b.clone()).sub(c));
    let sphere = to_const(
        None,
        h.greater_than_equal(0.)
            .select(h.max(0.).sqrt().sub(b), -1.),
    );

    // In disk coordinates the sphere's vertical offset cancels out.
    // Select a finite denominator for horizontal rays, which miss the disk.
    let d = ray.y();
    let t = to_const(
        None,
        camera_position()
            .y()
            .negate()
            .div(d.less_than(0.).select(d.clone(), 1.)),
    );
    let hit = to_const(None, camera_position().add(ray.mul(t.clone())));
    let disk = d
        .less_than(0.)
        .and(hit.dot(hit.clone()).less_than(radius2))
        .select(t, 1e6);
    let projected = origin.add(ray.mul(sphere.min(disk))).div(radius);
    sphere.greater_than(0.).select(projected, up)
}
