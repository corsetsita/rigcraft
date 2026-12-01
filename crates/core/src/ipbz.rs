//! Experimental WhatTheBrush importer. Serialized offsets, not native struct offsets.
use procraft_engine::brush::{Brush, Taper, SIZE_CURVE};
use procraft_engine::curve::Curve;
use procraft_engine::geom::Vec2;

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
fn f32_at(d: &[u8], at: usize) -> Option<f32> {
    let v = f32::from_bits(u32_at(d, at)?);
    v.is_finite().then_some(v)
}
fn curve(d: &[u8], at: usize) -> Option<(Curve, usize)> {
    let n = u32_at(d, at)? as usize;
    if !(2..=64).contains(&n) { return None; }
    let mut points = Vec::with_capacity(n);
    let mut p = at + 4;
    let mut prev = -1.0;
    for _ in 0..n {
        let x = f32_at(d, p)?;
        let y = f32_at(d, p + 4)?;
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) || x <= prev { return None; }
        points.push(Vec2::new(x, 1.0-y));
        prev = x;
        p += 8;
    }
    Some((Curve::new(&points), p))
}

pub(crate) fn read(payload: &[u8], filename: &str) -> Option<Brush> {
    if !payload.starts_with(b"IPBZ") || payload.len() > 1024*1024 { return None; }
    let header = payload.get(4..8)?;
    let known = [0x0001fc35u32,0x000222e2,0x0001fc34,0x000222e0,0x0001fc3d,0x0001fbd0,0x00022344];
    if !known.contains(&u32::from_be_bytes(header.try_into().ok()?)) { return None; }
    let d = miniz_oxide::inflate::decompress_to_vec_with_limit(payload.get(8..)?, 1024*1024).ok()?;
    if d.len() < 0xc6+4 || u32_at(&d,0)? != 0x01000202 || u32_at(&d,8)? != 0x00020000 { return None; }
    if u32_at(&d,4)? as usize != d.len()-12 || u32_at(&d,d.len()-4)? as i32 != 4-d.len() as i32 { return None; }
    let n = u16::from_be_bytes(d.get(0xc4..0xc6)?.try_into().ok()?) as usize;
    let name_bytes = d.get(0xc6..0xc6+n)?;
    let fallback = filename.rsplit_once('.').map_or(filename, |(s,_)| s);
    let name = std::str::from_utf8(name_bytes).ok().filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control)).unwrap_or(fallback);
    let size = f32_at(&d,0x14)?;
    let max = f32_at(&d,0x18)?;
    let opacity = f32_at(&d,0x24)?;
    if size <= 0.0 || max <= 0.0 || !(0.0..=1.0).contains(&opacity) { return None; }
    let mut b = Brush::round_pen();
    b.name = if name.is_empty() { "IPBZ brush".into() } else { name.to_owned() };
    b.pressure_size = 0.0;
    b.pressure_opacity = 0.0;
    b.pen_taper = Taper::NONE;
    b.touch_taper = Taper::NONE;
    b.min_size = 0.5;
    b.max_size = max.max(0.5).min(b.most_size()*b.size_unit());
    let span = b.biggest()-b.min_size;
    let slider = if span > 0.0 { ((size-b.min_size)/span).clamp(0.0,1.0).powf(1.0/SIZE_CURVE) } else { 0.0 };
    b.sliders = [Some([slider,opacity]);3];
    // Current and intermediate layouts: the curve block follows the name-dependent base.
    // Only enable curves if both parse and the remaining suffix has an observed length.
    let start = 0x12e+n;
    if let Some((g,next)) = curve(&d,start) {
        if let Some((o,end)) = curve(&d,next) {
            if matches!(d.len().checked_sub(end),Some(8 | 40)) {
                let flags = *d.get(start.checked_sub(18)?)?;
                if flags & 4 != 0 { b.size_curve=g; b.pressure_size=1.0; }
                if flags & 8 != 0 { b.opacity_curve=o; b.pressure_opacity=1.0; }
            }
        }
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid() { assert!(read(b"IPBZ", "bad.ipbz").is_none()); }
    #[test]
    fn synthetic_legacy() {
        let mut d=vec![0u8;316];
        for (at,v) in [(0,0x01000202u32),(4,304),(8,0x00020000),(0x14,3f32.to_bits()),(0x18,30f32.to_bits()),(0x24,0.73f32.to_bits()),(312,(-312i32) as u32)] {
            d[at..at+4].copy_from_slice(&v.to_be_bytes());
        }
        d[0xc4..0xc6].copy_from_slice(&4u16.to_be_bytes());
        d[0xc6..0xca].copy_from_slice(b"Test");
        let mut p=b"IPBZ\x00\x01\xfc\x35".to_vec();
        p.extend(miniz_oxide::deflate::compress_to_vec(&d,9));
        let b=read(&p,"test.ipbz").unwrap();
        assert_eq!(b.name,"Test");
        let [s,o]=b.sliders[0].unwrap();
        assert!((b.diameter(s)-3.0).abs()<0.01);
        assert!((b.opacity(o)-0.73).abs()<0.01);
    }
}
