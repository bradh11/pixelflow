use pf_render::{Canvas, Colors, EffectTime, Pixel, Rgba, Shade, Shader};
use pf_sequence::{EffectParams, LeavesParams, LeavesWind};

fn frame(p: LeavesParams, ms: u64, columns: u32, rows: u32) -> Vec<Rgba> {
    let shader = Shader::new(
        &EffectParams::Leaves(p),
        &EffectTime::within(0, 120_000, ms),
        Colors::new(&[pf_model::Rgb::BLUE]),
        123,
        Canvas { columns, rows },
    );
    (0..rows)
        .flat_map(|y| (0..columns).map(move |x| (x, y)))
        .map(|(x, y)| {
            shader.shade(&Pixel {
                u: x as f32 / (columns - 1).max(1) as f32,
                v: y as f32 / (rows - 1).max(1) as f32,
                index: y * columns + x,
                count: columns * rows,
            })
        })
        .collect()
}

fn lit(cells: &[Rgba]) -> usize {
    cells.iter().filter(|c| c.a > 0.5).count()
}

#[test]
fn leaves_fall_build_from_the_bottom_and_the_full_pile_blows_clear() {
    let p = LeavesParams::default();
    let early = frame(p, 1000, 12, 50);
    let growing = frame(p, 6000, 12, 50);
    let full = frame(p, 12_250, 12, 50);
    assert!(lit(&early) > 0 && lit(&early) < 100);
    assert!(lit(&growing[..12 * 15]) > 140, "a settled heap at the bottom");
    assert!(lit(&growing[12 * 35..]) < 60, "only falling leaves at the top");
    assert!(lit(&full) > 500, "the pile fills the pillar: {}", lit(&full));
    let blowing = frame(p, 13_500, 12, 50);
    assert_ne!(blowing, full);
    assert!(lit(&blowing) < lit(&full));
    assert_eq!(lit(&frame(p, 15_450, 12, 50)), 0, "gust clears every leaf");
    assert_eq!(lit(&frame(p, 16_000, 12, 50)), 0, "pause before the next fall");
    assert!(lit(&frame(p, 17_250, 12, 50)) > 0, "another cycle starts");
}

#[test]
fn a_low_pile_stops_at_its_height_and_palette_colors_are_optional() {
    let p = LeavesParams {
        pile_height: 30.0,
        ..LeavesParams::default()
    };
    let own = frame(p, 12_250, 32, 32);
    assert!(lit(&own[..32 * 10]) > 200);
    assert_eq!(lit(&own[32 * 12..]), 0);
    assert!(
        own.iter().filter(|c| c.a > 0.5).all(|c| c.r > c.b),
        "autumn colors even with a blue palette"
    );
    let blue = frame(
        LeavesParams {
            use_palette: true,
            ..p
        },
        12_250,
        32,
        32,
    );
    assert!(
        blue.iter()
            .filter(|c| c.a > 0.5)
            .all(|c| c.r == 0.0 && c.b == 1.0)
    );
}

#[test]
fn gusts_carry_leaves_toward_the_chosen_side_and_seeking_is_repeatable() {
    let center = |cells: &[Rgba]| {
        let xs: Vec<_> = cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.a > 0.5)
            .map(|(i, _)| (i % 32) as f32)
            .collect();
        xs.iter().sum::<f32>() / xs.len() as f32
    };
    let p = LeavesParams::default();
    let right = frame(p, 14_000, 32, 32);
    let left = frame(
        LeavesParams {
            wind: LeavesWind::Left,
            ..p
        },
        14_000,
        32,
        32,
    );
    assert!(center(&right) > center(&left) + 3.0);
    for at in [750, 7000, 12_250, 14_000, 15_450, 17_000, 60_000] {
        let saved = frame(p, at, 12, 50);
        let _ = frame(p, 90_000, 12, 50);
        assert_eq!(saved, frame(p, at, 12, 50));
    }
}
