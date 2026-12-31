//! Images made ready for the GPU.

/// An image with the smaller versions that keep it smooth when it is drawn
/// small.
///
/// Making them takes most of the time an image costs. A window that loads many
/// images, or plays a video, makes its pictures on another thread and hands
/// them to [`Context::add_picture`](crate::Context::add_picture).
#[derive(Clone, Debug)]
pub struct Picture {
    /// The whole image, then each version at half the size of the one before,
    /// down to one pixel. Empty for an image without pixels.
    pub(crate) levels: Vec<(u32, u32, Vec<u8>)>,
}

impl Picture {
    /// Takes `width` by `height` pixels in RGBA order, 8 bits per channel.
    ///
    /// # Panics
    ///
    /// When `rgba` does not hold exactly `width * height * 4` bytes.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        let bytes = width as u64 * height as u64 * 4;
        assert_eq!(rgba.len() as u64, bytes, "image data does not match its size");
        let mut levels = Vec::new();
        if bytes > 0 {
            levels.push((width, height, rgba));
        }
        while let Some((w, h, rgba)) = levels.last()
            && (*w, *h) != (1, 1)
        {
            let next = halve(rgba, *w, *h);
            levels.push(next);
        }
        Self { levels }
    }

    /// Width and height in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.levels.first().map_or((0, 0), |(w, h, _)| (*w, *h))
    }

    /// The pixels of the whole image, in RGBA order.
    pub fn rgba(&self) -> &[u8] {
        self.levels.first().map_or(&[], |(_, _, rgba)| rgba)
    }
}

/// Box filtered half size image.
pub(crate) fn halve(src: &[u8], w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity(nw as usize * nh as usize * 4);
    let row = |y: u32| &src[y.min(h - 1) as usize * w as usize * 4..][..w as usize * 4];
    let mean = |a: &[u8], b: &[u8], c: &[u8], d: &[u8]| {
        std::array::from_fn::<u8, 4, _>(|i| {
            ((a[i] as u16 + b[i] as u16 + c[i] as u16 + d[i] as u16 + 2) / 4) as u8
        })
    };
    for y in 0..nh {
        let (top, bottom) = (row(y * 2), row(y * 2 + 1));
        if w == 1 {
            out.extend(mean(top, top, bottom, bottom));
            continue;
        }
        for (a, b) in top.chunks_exact(8).zip(bottom.chunks_exact(8)) {
            out.extend(mean(&a[..4], &a[4..], &b[..4], &b[4..]));
        }
    }
    (nw, nh, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halving_keeps_the_average() {
        let (w, h, out) = halve(&[0, 0, 0, 255, 200, 100, 0, 255], 2, 1);
        assert_eq!((w, h, out), (1, 1, vec![100, 50, 0, 255]));
    }

    #[test]
    fn halving_averages_and_stops_at_one_pixel() {
        let (w, h, px) = halve(&[0, 0, 0, 255, 200, 100, 50, 255], 2, 1);
        assert_eq!((w, h), (1, 1));
        assert_eq!(px, [100, 50, 25, 255]);
    }
}
