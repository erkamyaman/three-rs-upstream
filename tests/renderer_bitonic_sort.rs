//! Exercise the same GPU storage and step sequence as BitonicSort.js.
use three_rs::addons::bitonic_sort::{plan, BitonicSort, Dispatch};
use three_rs::nodes::tsl::{instanced_array, storage_data};
use three_rs::nodes::Type;
use three_rs::{Renderer, RendererParameters};

#[test]
fn dispatch_limits_and_counts() {
    for (n, lanes) in [(0, 64), (1, 64), (6, 2), (16, 3), (2048, 512)] {
        assert!(plan(n, lanes).is_none());
    }
    assert!(BitonicSort::new(&instanced_array(8, Type::F32), 4).is_none());
    let keys = storage_data(&[3, 2, 1, 0], Type::U32);
    assert!(BitonicSort::new(&keys.to_atomic(), 2).is_none());
    assert!(BitonicSort::new(&keys.to_read_only(), 2).is_none());
    assert!(BitonicSort::new(&instanced_array(1 << 20, Type::U32), 1).is_none());
    assert_eq!(plan(8, 64).unwrap().workgroup_size, 4);
    let page = plan(16_384, 0).unwrap();
    assert_eq!((page.workgroup_size, page.dispatch_size), (64, 8192));
    assert_eq!((page.swap_op_count, page.step_count), (105, 36));
    assert_eq!(page.dispatches.len(), 72);
    assert!(!page.dispatches.contains(&Dispatch::Align));
}

#[test]
fn step_metadata_drives_the_next_merge_and_resets_after_alignment() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    let data = storage_data(&[7, 4, 2, 5, 1, 0, 6, 3], Type::U32);
    let mut sort = BitonicSort::new(&data, 1).unwrap();
    for expected in [
        [3, 4, 4],
        [2, 2, 4],
        [3, 8, 8],
        [4, 4, 8],
        [2, 2, 8],
        [1, 2, 2],
    ] {
        sort.compute_step(&mut renderer).unwrap();
        assert_eq!(
            renderer
                .read_storage_buffer_u32(sort.info_storage())
                .unwrap(),
            expected
        );
    }
    assert_eq!(
        renderer.read_storage_buffer_u32(&data).unwrap(),
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
}

#[test]
fn sorts_unsigned_keys_in_place_in_one_and_many_workgroups() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    for (count, lanes) in [(2, 64), (8, 64), (16, 4), (64, 4), (16_384, 64)] {
        let mut keys: Vec<u32> = (0..count)
            .map(|i| match i % 11 {
                0 => u32::MAX,
                1 => 0,
                2 => 0x8000_0001,
                3 => 0x8000_0000,
                4 => u32::MAX - 1,
                _ => 0x9e37_79b9u32.wrapping_mul(i),
            })
            .collect();
        let data = storage_data(&keys, Type::U32);
        let mut sort = BitonicSort::new(&data, lanes).unwrap();
        let expected = plan(count, lanes).unwrap();
        assert_eq!(sort.step_count(), expected.step_count);
        let calls = renderer.info().compute.calls;
        sort.compute_step(&mut renderer).unwrap();
        let block = (expected.workgroup_size * 2) as usize;
        for chunk in keys.chunks_exact_mut(block) {
            chunk.sort_unstable();
        }
        assert_eq!(
            renderer.read_storage_buffer_u32(&data).unwrap(),
            keys,
            "first step n={count}"
        );
        if count > block as u32 {
            let span = 2 * block as u32;
            assert_eq!(
                renderer
                    .read_storage_buffer_u32(sort.info_storage())
                    .unwrap(),
                [3, span, span]
            );
            sort.compute(&mut renderer).unwrap();
        }
        assert_eq!(
            (renderer.info().compute.calls - calls) as usize,
            expected.dispatches.len()
        );
        keys.sort_unstable();
        assert_eq!(
            renderer.read_storage_buffer_u32(&data).unwrap(),
            keys,
            "full sort n={count}"
        );
        assert_eq!(
            renderer
                .read_storage_buffer_u32(sort.info_storage())
                .unwrap(),
            [1, 2, 2]
        );
        sort.compute(&mut renderer).unwrap();
        assert_eq!(
            renderer.read_storage_buffer_u32(&data).unwrap(),
            keys,
            "reused n={count}"
        );
    }
}
