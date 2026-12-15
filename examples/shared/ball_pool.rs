//! Fixed-step sphere and box contacts for the ball-pool example.
//! Uses the settings of the page's Bounce 1.8.1 world. Only unit-mass
//! solid spheres in an axis-aligned room are needed, so there is no
//! general convex collider, sleeping or persistent manifold cache here.
use three_rs::{Quaternion, Vector3};

pub const RADIUS: f64 = 0.4;
pub const HEIGHT: f64 = 6.;
pub const DEPTH: f64 = 8.;
const STEP: f64 = 1. / 60.;
const INVERSE_INERTIA: f64 = 2.5 / (RADIUS * RADIUS);

#[derive(Clone, Copy, Default)]
pub struct Ball {
    pub position: Vector3,
    pub rotation: Quaternion,
    pub velocity: Vector3,
    pub spin: Vector3,
}

fn difference(a: Vector3, b: Vector3) -> Vector3 {
    let mut delta = a;
    delta.sub(&b);
    delta
}

fn scale(mut v: Vector3, s: f64) -> Vector3 {
    v.multiply_scalar(s);
    v
}

impl Ball {
    fn velocity_at(&self, offset: Vector3) -> Vector3 {
        let mut v = self.velocity;
        v.add(&self.spin.crossed(&offset));
        v
    }
    fn impulse(&mut self, impulse: Vector3, offset: Vector3) {
        self.velocity.add(&impulse);
        self.spin
            .add_scaled_vector(&offset.crossed(&impulse), INVERSE_INERTIA);
    }
    fn rotate(&mut self, delta: Vector3) {
        let angle = delta.length();
        if angle > 1e-6 {
            let mut q = Quaternion::default();
            q.set_from_axis_angle(&scale(delta, 1. / angle), angle);
            self.rotation.premultiply(&q).normalize();
        }
    }
}

struct Contact {
    a: usize,
    b: Option<usize>,
    normal: Vector3,
    gap: f64,
    initial_delta: Vector3,
    rebound: f64,
    normal_impulse: f64,
    friction_impulse: Vector3,
}

impl Contact {
    fn new(balls: &[Ball], a: usize, b: Option<usize>, normal: Vector3, gap: f64) -> Self {
        let other = b.map(|index| balls[index]).unwrap_or_default();
        let speed = difference(other.velocity, balls[a].velocity).dot(&normal);
        Self {
            a,
            b,
            normal,
            gap,
            initial_delta: difference(other.position, balls[a].position),
            rebound: if speed < -2. { -0.5 * speed } else { 0. },
            normal_impulse: 0.,
            friction_impulse: Vector3::ZERO,
        }
    }
    fn velocity(&mut self, balls: &mut [Ball]) {
        let n = self.normal;
        let a = balls[self.a];
        let b = self.b.map(|index| balls[index]).unwrap_or_default();
        let arms = scale(n, RADIUS + self.gap * 0.5);
        let relative = difference(b.velocity_at(scale(arms, -1.)), a.velocity_at(arms));
        let closing = relative.dot(&n);
        let inv_mass = if self.b.is_some() { 2. } else { 1. };
        let total = (self.normal_impulse + (self.rebound - closing) / inv_mass).max(0.);
        let mut change = scale(n, total - self.normal_impulse);
        self.normal_impulse = total;

        // Tangential effective mass includes the angular response to a
        // rim impulse. Clamp both tangents together to the friction cone.
        let tangent = difference(relative, scale(n, closing));
        let inv_tangent = inv_mass * (1. + arms.length_sq() * INVERSE_INERTIA);
        let friction = if self.b.is_some() { 0.4 } else { 0.5 };
        let mut next = self.friction_impulse;
        next.add_scaled_vector(&tangent, -1. / inv_tangent)
            .clamp_length(0., friction * total);
        change.add(&difference(next, self.friction_impulse));
        self.friction_impulse = next;
        balls[self.a].impulse(scale(change, -1.), arms);
        if let Some(index) = self.b {
            balls[index].impulse(change, scale(arms, -1.));
        }
    }
    fn position(&self, balls: &mut [Ball]) {
        let a = balls[self.a].position;
        let b = self
            .b
            .map(|index| balls[index].position)
            .unwrap_or(Vector3::ZERO);
        let drift = difference(difference(b, a), self.initial_delta);
        let depth = (-self.gap - drift.dot(&self.normal) - 0.02).clamp(0., 0.2);
        if depth <= 0. {
            return;
        }
        let inv_mass = if self.b.is_some() { 2. } else { 1. };
        let correction = 0.2 * depth / inv_mass;
        balls[self.a]
            .position
            .add_scaled_vector(&self.normal, -correction);
        if let Some(index) = self.b {
            balls[index]
                .position
                .add_scaled_vector(&self.normal, correction);
        }
    }
}

pub struct Pool {
    pub balls: Vec<Ball>,
    pub width: f64,
    pub steps: usize,
    elapsed: f64,
    contacts: Vec<Contact>,
    order: Vec<usize>,
}
impl Pool {
    pub fn new(width: f64, balls: Vec<Ball>) -> Self {
        let order = (0..balls.len()).collect();
        Self {
            balls,
            width,
            steps: 0,
            elapsed: 0.,
            contacts: Vec::new(),
            order,
        }
    }
    fn contacts(&mut self) {
        self.contacts.clear();
        let balls = &self.balls;
        let lower = [-self.width * 0.5, 0., -DEPTH * 0.5];
        let upper = [self.width * 0.5, HEIGHT, DEPTH * 0.5];
        // Sweep along X and only visit overlapping intervals.
        self.order.sort_unstable_by(|&i, &j| {
            balls[i]
                .position
                .x
                .total_cmp(&balls[j].position.x)
                .then(i.cmp(&j))
        });
        for (start, &i) in self.order.iter().enumerate() {
            let center = balls[i].position;
            for axis in 0..3 {
                let v = center.get_component(axis);
                for (sign, gap) in [
                    (-1., v - lower[axis] - RADIUS),
                    (1., upper[axis] - v - RADIUS),
                ] {
                    if gap <= 0. {
                        let mut n = Vector3::ZERO;
                        n.set_component(axis, sign);
                        self.contacts.push(Contact::new(balls, i, None, n, gap));
                    }
                }
            }
            for &j in &self.order[start + 1..] {
                let delta = difference(balls[j].position, center);
                if delta.x > 2. * RADIUS {
                    break;
                }
                if delta.length_sq() > (2. * RADIUS).powi(2) {
                    continue;
                }
                let distance = delta.length();
                let normal = if distance > 1e-10 {
                    scale(delta, 1. / distance)
                } else {
                    Vector3::new(1., 0., 0.)
                };
                self.contacts.push(Contact::new(
                    balls,
                    i,
                    Some(j),
                    normal,
                    distance - 2. * RADIUS,
                ));
            }
        }
    }

    pub fn step(&mut self) {
        for ball in &mut self.balls {
            ball.velocity.y -= 9.81 * STEP;
            ball.velocity
                .multiply_scalar(1. - 0.1 * STEP)
                .clamp_length(0., 30.);
            ball.spin
                .multiply_scalar(1. - 0.1 * STEP)
                .clamp_length(0., 20.);
        }
        self.contacts();
        for _ in 0..6 {
            for contact in &mut self.contacts {
                contact.velocity(&mut self.balls);
            }
        }
        for ball in &mut self.balls {
            ball.position.add_scaled_vector(&ball.velocity, STEP);
            ball.rotate(scale(ball.spin, STEP));
        }
        for _ in 0..2 {
            for contact in &self.contacts {
                contact.position(&mut self.balls);
            }
        }
        self.steps += 1;
    }
    pub fn advance(&mut self, delta: f64) {
        // Bounce.advanceTime(1/60, 0) treats the first zero as one step.
        self.elapsed += if delta == 0. && self.steps == 0 {
            STEP
        } else {
            delta
        };
        while self.elapsed >= STEP {
            self.step();
            self.elapsed -= STEP;
        }
    }
}
