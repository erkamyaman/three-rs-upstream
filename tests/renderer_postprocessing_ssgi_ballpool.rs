//! Scene input, rigid contacts and pointer behavior for the ball pool.
//! Physics probes use the pinned page before and after its first 60 Hz step.
#[path = "../examples/webgpu_postprocessing_ssgi_ballpool.rs"]
#[allow(dead_code)]
mod page;

use page::ball_pool::{Ball, Pool, RADIUS};
use three_rs::Vector3;

#[test]
fn fixed_step_contacts_bounce_and_conserve_linear_momentum() {
    let mut pool = Pool::new(
        10.,
        vec![
            Ball {
                position: Vector3::new(-RADIUS, 3., 0.),
                velocity: Vector3::new(3., 0., 0.),
                ..Default::default()
            },
            Ball {
                position: Vector3::new(RADIUS, 3., 0.),
                velocity: Vector3::new(-3., 0., 0.),
                ..Default::default()
            },
        ],
    );
    pool.advance(1. / 120.);
    assert_eq!(pool.steps, 0);
    pool.advance(1. / 120.);
    assert_eq!(pool.steps, 1);
    let a = pool.balls[0];
    let b = pool.balls[1];
    assert!((a.velocity.x + b.velocity.x).abs() < 1e-10);
    assert!((a.velocity.x + 1.5 * (1. - 0.1 / 60.)).abs() < 1e-10);
    assert!((a.velocity.y + 9.81 / 60. * (1. - 0.1 / 60.)).abs() < 1e-10);
    // A glancing floor strike also transfers angular momentum.
    let mut rolling = Pool::new(
        10.,
        vec![Ball {
            position: Vector3::new(0., RADIUS, 0.),
            velocity: Vector3::new(1., -4., 0.),
            ..Default::default()
        }],
    );
    rolling.step();
    let v = rolling.balls[0];
    assert!(v.velocity.y > 0. && v.velocity.x < 1. && v.spin.z < 0.);
}

#[test]
fn page_syncs_the_contact_solution_and_rebuilds_the_box() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    assert_eq!(app.pool.balls.len(), 412);
    assert_eq!(app.walls.len(), 5);
    let start = Vector3::new(
        -2.7866022249847453,
        3.8490164398008346,
        -0.06471494981451542,
    );
    assert!(app.pool.balls[0].position.distance_to(&start) < 1e-9);
    page::animate(&mut app);
    assert_eq!(app.pool.steps, 1);
    let refs = [
        (0, [-2.7755839, 3.8164725, -0.0878522]),
        (1, [4.1320654, 2.7669747, -3.0430792]),
        (2, [-1.7184072, 4.5933504, 1.0206971]),
        (121, [-2.1978, 3.7655314, 2.6130421]),
        (411, [-1.689746, 4.1453438, -3.087459]),
    ];
    // The dynamic BVH and sweep-and-prune visit simultaneous contacts
    // in different orders. Keep drift below 5% of a ball's radius.
    {
        let obj = app.balls.borrow();
        let instances = obj.payload.instanced_mesh().unwrap();
        for (i, [x, y, z]) in refs {
            let mut p = Vector3::ZERO;
            p.set_from_matrix_position(&instances.matrix_at(i));
            assert!(app.pool.balls[i].position.distance_to(&p) < 1e-6);
            assert!(
                p.distance_to(&Vector3::new(x, y, z)) < 0.05 * RADIUS,
                "{i}: {p:?}"
            );
        }
    }
    page::pointer_move(&mut app, 0.5, -0.5);
    three_rs::testing::pin_time(Some(20.));
    app.pointer_down = true;
    page::animate(&mut app);
    assert!(app.light.borrow().position.x > 0. && app.light.borrow().position.y < 3.);
    assert_eq!(app.pool.steps, 2);
    app.pointer_down = false;
    page::resize(&mut app, 320., 320.);
    assert_eq!(app.pool.balls.len(), 257);
    assert_eq!(app.pool.steps, 0);
    three_rs::testing::pin_time(Some(40.));
    page::animate(&mut app);
    let (w, h, _) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (320, 320));
    // Keep the solver running after a resize. Check enclosure and unit
    // rotations after the initial pile has dropped onto the floor.
    for _ in 0..180 {
        app.pool.step();
    }
    for ball in &app.pool.balls {
        assert!(ball.position.x.abs() < 3.);
        assert!((0.0..6.0).contains(&ball.position.y));
        assert!(ball.position.z.abs() < 4.);
        assert!((ball.rotation.dot(&ball.rotation) - 1.).abs() < 1e-8);
    }
    three_rs::testing::pin_time(None);
}
