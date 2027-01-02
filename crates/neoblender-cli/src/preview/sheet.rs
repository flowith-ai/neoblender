use neoblender_ir::Timeline;
use neoblender_render::ImageBuffer;

pub(super) struct Sheet {
    pub frames: Vec<u32>,
    pub image: ImageBuffer,
    cell: (u32, u32),
    next: usize,
    fps: f64,
}

impl Sheet {
    pub fn new(timeline: Timeline, (w, h): (u32, u32)) -> Self {
        let n = timeline.frame_count().min(9);
        let frames = timeline.sample_times(n as usize).map(|t| t.round() as u32).collect();
        let cell = (w.max(240), h + 36);
        let image = ImageBuffer::new(cell.0 * n.min(3), cell.1 * n.div_ceil(3), [19, 25, 33, 255]);
        Self {
            frames,
            image,
            cell,
            next: 0,
            fps: timeline.fps,
        }
    }

    pub fn take(&mut self, frame: u32, image: &ImageBuffer) {
        if self.frames.get(self.next) != Some(&frame) {
            return;
        }
        let x = (self.next as u32 % 3) * self.cell.0;
        let y = (self.next as u32 / 3) * self.cell.1;
        self.image.blit(image, x + (self.cell.0 - image.width) / 2, y);
        let t = (frame - self.frames[0]) as f64 / self.fps;
        let label = format!("F{frame}  {t:.3} S");
        let scale = if label.len() as u32 * 12 + 16 <= self.cell.0 {
            2
        } else {
            1
        };
        self.image.draw_text_5x7(
            x as i32 + 10,
            (y + image.height + 10) as i32,
            &label,
            [202, 234, 239, 255],
            scale,
        );
        self.next += 1;
    }
}
