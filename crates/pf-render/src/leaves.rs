//! Autumn leaves, drawn from time alone: flutter down, settle bottom to top, then a gust
//! lifts the full pile off the grid. No simulation history is needed when seeking or exporting.

use crate::color::{Colors, Rgba};
use crate::effects::{Canvas, EffectTime, Shade, hash, hash01};
use crate::geometry::Pixel;
use crate::raster::Raster;
use pf_sequence::{LeavesParams, LeavesWind};
use std::f32::consts::TAU;

const AUTUMN: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.015],
    [1.0, 0.62, 0.025],
    [0.82, 0.065, 0.015],
    [1.0, 0.85, 0.12],
    [0.54, 0.22, 0.035],
];

pub struct Leaves {
    raster: Raster,
}

impl Leaves {
    pub fn new(p: &LeavesParams, time: &EffectTime, colors: Colors, seed: u64, canvas: Canvas) -> Self {
        let mut raster = Raster::new(canvas);
        let (w, h) = (raster.width as f32, raster.height as f32);
        let fill = f64::from(p.fill_time);
        let blow = f64::from(p.blow_time);
        let gust_at = fill + 0.5;
        let cycle = gust_at + blow + 0.75;
        let seconds = time.seconds();
        let at = seconds.rem_euclid(cycle);
        if at >= gust_at + blow {
            return Self { raster };
        }
        let seed = hash(seed, (seconds / cycle).floor() as u64, 0x1EAF);
        let pile = h * p.pile_height / 100.0;
        let diameter = p.size.max((w * pile / 20_000.0).sqrt());
        let columns = (w / diameter).ceil().max(1.0) as u32;
        let rows = (pile / diameter).ceil().max(1.0) as u32;
        let total = u64::from(columns) * u64::from(rows);
        let fall = f64::from(1.0 / p.speed).min(fill * 0.4);
        let way = if p.wind == LeavesWind::Left { -1.0 } else { 1.0 };
        for i in 0..total {
            let rand = |k| hash01(seed, i, k);
            let row = i / u64::from(columns);
            // Deal each row across the width in a different order as it fills.
            let offset = hash(seed, row, 7) % u64::from(columns);
            let column = (i + offset) % u64::from(columns);
            let landing = fall + (fill - fall) * (i as f64 + 0.5) / total as f64;
            let falling = ((landing - at) / fall).clamp(0.0, 1.0) as f32;
            if at < landing - fall {
                continue;
            }
            let target_x = (column as f32 + 0.5) * w / columns as f32;
            let target_y = (row as f32 + 0.45) * pile / rows as f32;
            let phase = rand(1) * TAU;
            let flutter = (at as f32 * 4.0 + phase).sin();
            let mut x = target_x + falling * p.flutter * diameter * 2.0 * flutter;
            let mut y = target_y + falling * (h + diameter - target_y);
            let mut angle = phase + falling * (at as f32 * 3.0 + phase).sin();
            if at > gust_at {
                // A staggered gust peels the pile up rather than fading a solid block.
                let release = f64::from(rand(2)) * 0.18;
                let fly = (((at - gust_at) / blow - release) / 0.78).clamp(0.0, 1.0) as f32;
                x += way * (w + 3.0 * diameter) * fly * fly * 1.5;
                y += fly * (h * (0.3 + rand(3) * 0.7)) + fly * (1.0 - fly) * flutter * diameter * 3.0;
                angle += fly * (5.0 + rand(4) * 7.0);
            }
            let color = if p.use_palette {
                colors.get(hash(seed, i, 5))
            } else {
                AUTUMN[(hash(seed, i, 5) % AUTUMN.len() as u64) as usize]
            };
            leaf(&mut raster, x, y, diameter, angle, color);
        }
        Self { raster }
    }
}

/// A pointed blade with two smaller side lobes. At two cells it becomes crisp warm flecks;
/// on a bigger panel the lobes, stem, and tumbling orientation can be seen.
fn leaf(raster: &mut Raster, x: f32, y: f32, size: f32, angle: f32, color: [f32; 3]) {
    let radius = size * 0.8;
    let (sin, cos) = angle.sin_cos();
    let left = ((x - radius).floor() as i32).max(0);
    let right = ((x + radius).ceil() as i32).min(raster.width - 1);
    let bottom = ((y - radius).floor() as i32).max(0);
    let top = ((y + radius).ceil() as i32).min(raster.height - 1);
    for cy in bottom..=top {
        for cx in left..=right {
            let (dx, dy) = ((cx as f32 + 0.5 - x) / size, (cy as f32 + 0.5 - y) / size);
            let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
            let blade = u.abs() * 1.4 + (v - 0.06).abs() < 0.66;
            let lobes = (u.abs() - 0.28).abs() + (v + 0.02).abs() < 0.34;
            let stem = size >= 3.0 && u.abs() < 0.065 && (-0.75..-0.3).contains(&v);
            if blade || lobes || stem {
                let vein = size >= 4.0 && u.abs() < 0.055 && v.abs() < 0.4;
                let shade = if stem || vein { 0.55 } else { 1.0 };
                raster.set(cx, cy, Rgba::opaque(color.map(|c| c * shade)));
            }
        }
    }
}

impl Shade for Leaves {
    fn shade(&self, px: &Pixel) -> Rgba {
        self.raster.at(px)
    }
}
