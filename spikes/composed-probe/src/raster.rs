//! What ways 1 and 3 share: something that turns a display list into the
//! RGBA bytes of one frame (opaque, so premultiplied or not is the same).

use crate::scene::{Measure, Op};

pub trait Raster {
    fn measure(&mut self) -> &mut dyn Measure;
    fn draw(&mut self, ops: &[Op]) -> &[u8];
}
