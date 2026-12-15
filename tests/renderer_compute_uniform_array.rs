//! A compute dispatch can read uniform arrays alongside writable storage.

use std::{cell::Cell, rc::Rc};
use three_rs::nodes::tsl::{
    float, instance_index, instanced_array, uniform_array_live, uniform_array_vec3, vec4_join,
};
use three_rs::nodes::{ComputeFlow, NodeBuilder, Type};
use three_rs::{Renderer, RendererParameters};

#[test]
fn compute_reads_static_and_live_uniform_arrays_each_dispatch() {
    let y = Rc::new(Cell::new(2.));
    let live = uniform_array_live(2, {
        let y = y.clone();
        move || vec![0., y.get(), 0., 0., 0., -y.get(), 0., 0.]
    });
    let fixed = uniform_array_vec3(&[[1., 0., 3.], [4., 0., 6.]]);
    let out = instanced_array(2, Type::Vec4);
    let i = instance_index();
    let sum = fixed
        .element_xyz(i.clone())
        .add(live.element_xyz(i.clone()));
    let flow = ComputeFlow::new(
        vec![out.element(i).assign(vec4_join(vec![sum, float(1.)]))],
        2,
    );
    let shader = NodeBuilder::new().build_compute(&flow).wgsl;
    assert_eq!(
        shader.matches("var<uniform> NodeBuffer_").count(),
        2,
        "{shader}"
    );
    assert_eq!(
        shader.matches("var<storage, read_write>").count(),
        1,
        "{shader}"
    );

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    for value in [2., 5.] {
        y.set(value);
        renderer.compute(&flow).unwrap();
        let v = value as f32;
        assert_eq!(
            renderer.read_storage_buffer(&out).unwrap(),
            [1., v, 3., 1., 4., -v, 6., 1.]
        );
    }
}
