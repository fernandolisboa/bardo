//! Draws the guide's test cards of the finishes (#445): the test card in
//! each finish, in a 16:9 frame and a 9:16 one side by side, through the
//! render's own filter graph, as `docs/guide/images/finish-<code>.jpg`.
//!
//!     cargo xtask fetch-ffmpeg
//!     cargo run -p bardo-media --example finish_cards
//!
//! Run it again whenever a finish's filters change; a test in `bardo-app`
//! checks that every finish has its picture.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bardo_domain::Finish;
use bardo_media::ffmpeg::{ClipSource, Ffmpeg, FrameSize, Framing, RenderPlan, VideoClip};
use image::{ImageBuffer, Rgb, RgbImage};

/// The 16:9 frame; the 9:16 one is as tall.
const WIDE: FrameSize = FrameSize::new(384, 216);
const TALL: FrameSize = FrameSize::new(122, 216);
/// Between the two frames and around them.
const GAP: u32 = 12;
/// The ground around the frames: a dark grey, so black bars still show.
const GROUND: Rgb<u8> = Rgb([0x2a, 0x2a, 0x2e]);

fn frame(ffmpeg: &Ffmpeg, card: &Path, finish: Finish, size: FrameSize) -> Vec<u8> {
    let plan = RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Still(card.to_path_buf()),
            start: Duration::ZERO,
            duration: Duration::from_millis(100),
            framing: Framing::Crop { x: 0.5, y: 0.5 },
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: Duration::ZERO,
            last_frame: None,
            finish,
        }],
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    };
    ffmpeg
        .preview(&plan, Duration::ZERO, size, (30, 1))
        .expect("the preview starts")
        .next_frame()
        .expect("a frame")
        .bgra
}

fn paste(sheet: &mut RgbImage, bgra: &[u8], size: FrameSize, left: u32, top: u32) {
    for (index, pixel) in bgra.chunks(4).enumerate() {
        let index = index as u32;
        let (x, y) = (index % size.width, index / size.width);
        sheet.put_pixel(left + x, top + y, Rgb([pixel[2], pixel[1], pixel[0]]));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("docs/guide/images");
    std::fs::create_dir_all(&out)?;
    let ffmpeg = Ffmpeg::locate()?;
    let work = std::env::temp_dir().join("bardo-finish-cards");
    std::fs::create_dir_all(&work)?;
    let card = work.join("card.png");
    ffmpeg.draw_test_card(&card)?;
    // Neutral draws as None on a progressive card of square pixels: one
    // picture shows both.
    for finish in Finish::ALL.into_iter().filter(|f| *f != Finish::Neutral) {
        let width = GAP * 3 + WIDE.width + TALL.width;
        let height = GAP * 2 + WIDE.height;
        let mut sheet: RgbImage = ImageBuffer::from_pixel(width, height, GROUND);
        paste(
            &mut sheet,
            &frame(&ffmpeg, &card, finish, WIDE),
            WIDE,
            GAP,
            GAP,
        );
        paste(
            &mut sheet,
            &frame(&ffmpeg, &card, finish, TALL),
            TALL,
            GAP * 2 + WIDE.width,
            GAP,
        );
        let path = out.join(format!("finish-{}.jpg", finish.code()));
        let mut file = std::io::BufWriter::new(std::fs::File::create(&path)?);
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 85).encode_image(&sheet)?;
        println!("{}", path.display());
    }
    Ok(())
}
