use super::*;

fn triangle() -> (Asset, Material) {
    (
        Asset {
            mat: 0,
            base: 3,
            stride: 0,
            count: 2,
            channel: 7,
        },
        Material {
            offset: 0,
            flags: 0,
            attrs: 6,
            channels: 2,
            strand_channels: None,
            power: 0.,
        },
    )
}

#[test]
fn mesh_rejects_out_of_bounds_corner_attributes_and_channels() {
    let (asset, mut material) = triangle();
    assert!(mesh(&asset, &material, [9, 0, 19, 0]).is_ok());
    assert!(mesh(&asset, &material, [8, 0, 19, 0]).is_err());
    assert!(mesh(&asset, &material, [9, 0, 18, 0]).is_err());
    material.attrs = 3;
    assert!(mesh(&asset, &material, [9, 0, 19, 0]).is_err());
}

#[test]
fn hair_counts_control_points_and_roots_separately() {
    let (mut asset, mut material) = triangle();
    asset.stride = 4;
    material.attrs = 0;
    material.channels = 1;
    assert!(mesh(&asset, &material, [0, 11, 0, 9]).is_ok());
    assert!(mesh(&asset, &material, [0, 11, 0, 8]).is_err());
    assert!(mesh(&asset, &material, [0, 10, 0, 9]).is_err());
    material.channels = 2;
    assert!(mesh(&asset, &material, [0, 11, 4, 9]).is_err());
    material.strand_channels = Some([0, 7]);
    assert!(mesh(&asset, &material, [0, 11, 4, 9]).is_ok());
    assert!(mesh(&asset, &material, [0, 11, 3, 9]).is_err());
    asset.stride = 1;
    assert!(mesh(&asset, &material, [0, 11, 0, 9]).is_err());
}

#[test]
fn instance_index_and_world_area_are_per_placement() {
    for invalid in [1.5, -1., 2., f32::NAN, f32::INFINITY] {
        assert!(index(invalid, 2).is_err());
    }
    assert_eq!(index(1., 2).unwrap(), 1);
    let mut tri = [[0.; 8]; 3];
    tri[1][0] = 1.;
    tri[2][1] = 1.;
    let mut a = [0.; 16];
    a[0] = -2.;
    a[4] = 3.;
    a[8] = 1.;
    a[9] = 42.;
    assert_eq!(area(&a, &tri), 3.);
    a[0] = 1.;
    assert_eq!(area(&a, &tri), 1.5);
}
