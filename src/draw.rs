//! The button, drawn pixel by pixel from distance functions (sharp at any DPI).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look { Idle, Recording, Processing, File, Nothing }

type C = [f32; 3];
const WHITE: C = [1.0, 1.0, 1.0];

/// Premultiplied BGRA pixels, `size` x `size`. `t`: seconds, `level`: loudness, or for `File` how much is done, 0..1.
pub fn render(px: &mut [u32], size: usize, look: Look, t: f32, level: f32) {
    let s = 64.0 / size as f32; // draw in a 64 x 64 space
    let body: C = match look {
        Look::Idle => [0.13, 0.20, 0.33],
        Look::Recording => [0.86, 0.15, 0.18],
        Look::Processing | Look::File => [0.12, 0.39, 0.80],
        Look::Nothing => [0.42, 0.45, 0.50],
    };
    for (i, out) in px.iter_mut().enumerate() {
        let x = ((i % size) as f32 + 0.5) * s - 32.0;
        let y = ((i / size) as f32 + 0.5) * s - 32.0;
        let r = x.hypot(y);
        let cover = |d: f32| (0.5 - d / s).clamp(0.0, 1.0);
        let (mut c, mut a) = ([0.0f32; 3], 0.0f32); // premultiplied
        let mut over = |col: C, k: f32| {
            for j in 0..3 { c[j] = col[j] * k + c[j] * (1.0 - k) }
            a = k + a * (1.0 - k);
        };
        let shadow = (1.0 - (x.hypot(y - 1.5) - 21.0) / 7.0).clamp(0.0, 1.0);
        over([0.0; 3], 0.30 * shadow * shadow);
        if look == Look::Recording { over(body, 0.40 * cover(r - (24.0 + 7.0 * level))) }
        over(WHITE, 0.9 * cover(r - 23.5));
        over(body, cover(r - 22.0));
        if look == Look::Processing {
            let turn = (y.atan2(x) / std::f32::consts::TAU - t * 0.9).rem_euclid(1.0);
            over(WHITE, cover((r - 11.0).abs() - 1.8) * (0.2 + 0.8 * turn));
        } else if look == Look::File {
            // a sheet with lines of text, and the progress around it
            let done = (x.atan2(-y) / std::f32::consts::TAU).rem_euclid(1.0) < level;
            over(WHITE, cover((r - 17.5).abs() - 1.6) * if done { 1.0 } else { 0.25 });
            over(WHITE, cover((x.abs() - 6.5).max(y.abs() - 8.5)));
            for k in [-4.5, -0.5, 3.5] { over(body, cover((x.abs() - 4.0).max((y - k).abs() - 0.8))) }
        } else {
            // microphone: capsule, holder, stem, foot
            let capsule = x.hypot(y - y.clamp(-7.5, -0.5)) - 4.6;
            let arc = if y > -0.5 { (x.hypot(y + 0.5) - 8.2).abs() } else { (x.abs() - 8.2).hypot(y + 0.5) } - 1.1;
            let stem = x.hypot(y - y.clamp(8.0, 12.0)) - 1.1;
            let foot = (x - x.clamp(-4.0, 4.0)).hypot(y - 12.5) - 1.1;
            over(WHITE, cover(capsule.min(arc).min(stem).min(foot)));
            if look == Look::Nothing {
                let k = ((x + y) / 2.0).clamp(-11.0, 11.0);
                let slash = (x - k).hypot(y - k);
                over(body, cover(slash - 2.8));
                over(WHITE, cover(slash - 1.2));
            }
        }
        let b = |v: f32| (v * 255.0 + 0.5) as u32;
        *out = b(a) << 24 | b(c[0]) << 16 | b(c[1]) << 8 | b(c[2]);
    }
}
