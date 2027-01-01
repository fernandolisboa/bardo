//! Image generation (PRD story 36): an image provider (Nano Banana, through
//! the Gemini API) draws a scene from its prompt. The interface hides the
//! provider's protocol; callers say what to draw and with which model, and
//! get the image file back with what the provider counted.
//!
//! Each provider lists the picture models it offers, its default first, and
//! the ones it no longer serves with the offered model in their place, as
//! clip providers do (ADR-0061). No model takes over from another by
//! itself: a retired model is read as its replacement, which its provider
//! names; anything else is the caller's to offer.

use std::fmt;
use std::sync::Arc;

use crate::{ApiKey, AspectRatio, ClipModelError, Metered, ModelName, Provider, ProviderFailure};

/// A picture model of a provider, as the provider names it. Always valid:
/// present, no spaces, within limits (the rules of [`crate::ClipModelRef`]).
/// A provider whose model is drawn at a quality of its catalog's choosing
/// writes it after a slash, e.g. `gpt-image-2.6-sunburst/high`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImageModelRef {
    provider: Provider,
    model: String,
}

impl ImageModelRef {
    pub const MAX_MODEL_CHARS: usize = 100;

    pub fn new(provider: Provider, model: &str) -> Result<Self, ClipModelError> {
        let model = model.trim();
        if model.is_empty() {
            Err(ClipModelError::Required)
        } else if model.chars().count() > Self::MAX_MODEL_CHARS {
            Err(ClipModelError::TooLong)
        } else if model.chars().any(char::is_whitespace) {
            Err(ClipModelError::HasSpaces)
        } else {
            Ok(Self {
                provider,
                model: model.to_owned(),
            })
        }
    }

    pub fn provider(&self) -> Provider {
        self.provider
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}

impl fmt::Display for ImageModelRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.provider, self.model)
    }
}

/// A model a provider offers for pictures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageModel {
    pub id: ImageModelRef,
    /// How people call it, in parts: Nano Banana · 3.
    pub name: ModelName,
    /// The most reference pictures one request may send it.
    pub max_references: usize,
    /// Whether Bardo offers it for figures with nothing behind them
    /// ([`ImageGenerator::draw_figure`]), and what is known of it there.
    /// `None` takes it out: what it drew stays in use.
    pub figures: Option<Figures>,
}

/// What is known of a model that draws the poses of a character (#828).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Figures {
    /// Pictures were looked at side by side: it holds a face, its clothes
    /// and its size from pose to pose.
    Compared,
    /// Its provider says it draws them; nobody has compared it yet, which
    /// the user is told where it is picked.
    NotCompared,
}

/// A picture model a provider stopped serving, and the one it offers in its
/// place. A choice saved with `id` draws with `replacement` from then on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetiredImageModel {
    pub id: ImageModelRef,
    /// How people called it, e.g. "Nano Banana Pro Preview".
    pub name: String,
    /// One of the provider's `models`.
    pub replacement: ImageModelRef,
}

/// The offered model a saved choice names today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentImageModel<'a> {
    pub model: &'a ImageModel,
    /// The retired model that was saved, when `model` takes its place.
    pub replaces: Option<&'a RetiredImageModel>,
}

/// What `saved` names among `models` today: itself while it is offered,
/// else the model its provider serves in its place. `None` when neither is
/// offered: the caller asks the user, and draws with nothing by itself.
pub fn current_image_model<'a>(
    models: &'a [ImageModel],
    retired: &'a [RetiredImageModel],
    saved: &ImageModelRef,
) -> Option<CurrentImageModel<'a>> {
    let offered = |id: &ImageModelRef| models.iter().find(|model| model.id == *id);
    if let Some(model) = offered(saved) {
        return Some(CurrentImageModel {
            model,
            replaces: None,
        });
    }
    let gone = retired.iter().find(|gone| gone.id == *saved)?;
    Some(CurrentImageModel {
        model: offered(&gone.replacement)?,
        replaces: Some(gone),
    })
}

/// The picture model a picture is drawn with (#573): the channel's own
/// choice when it has one, else the user's default, else the catalog's
/// first model, each read through [`current_image_model`]. `Err` names a
/// saved choice that no provider offers, retired or not: the caller says
/// so and asks, and nothing is drawn with another model by itself.
pub fn picture_model_in_force<'a>(
    models: &'a [ImageModel],
    retired: &'a [RetiredImageModel],
    channel: Option<&ImageModelRef>,
    default: Option<&ImageModelRef>,
) -> Result<CurrentImageModel<'a>, ImageModelRef> {
    match channel.or(default) {
        Some(saved) => current_image_model(models, retired, saved).ok_or_else(|| saved.clone()),
        None => models
            .first()
            .map(|model| CurrentImageModel {
                model,
                replaces: None,
            })
            .ok_or_else(|| {
                ImageModelRef::new(crate::Provider::Gemini, "none").expect("a valid model name")
            }),
    }
}

/// The file format of a generated image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

impl ImageFormat {
    /// The format of a MIME type such as `image/png`, ignoring case and
    /// parameters.
    pub fn from_mime(mime: &str) -> Option<Self> {
        let essence = mime.split(';').next().unwrap_or_default().trim();
        match essence.to_ascii_lowercase().as_str() {
            "image/png" => Some(ImageFormat::Png),
            "image/jpeg" | "image/jpg" => Some(ImageFormat::Jpeg),
            "image/webp" => Some(ImageFormat::Webp),
            _ => None,
        }
    }

    /// The MIME type, e.g. `image/png`.
    pub fn mime(self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Webp => "image/webp",
        }
    }

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
        }
    }
}

/// The shape of a drawn image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageShape {
    /// A video frame: the video's format (#179).
    Frame(AspectRatio),
    /// 2:3, taller than wide: a persona's look (#188).
    Portrait,
}

impl ImageShape {
    /// The width-to-height ratio as providers write it, e.g. `2:3`.
    pub fn code(self) -> &'static str {
        match self {
            ImageShape::Frame(aspect) => aspect.code(),
            ImageShape::Portrait => "2:3",
        }
    }
}

impl From<AspectRatio> for ImageShape {
    fn from(aspect: AspectRatio) -> Self {
        ImageShape::Frame(aspect)
    }
}

/// An image sent with a request for the model to keep what it shows: a
/// cast member's portrait, so the person looks the same in every scene
/// (#246).
#[derive(Clone, PartialEq, Eq)]
pub struct ReferenceImage {
    pub bytes: Vec<u8>,
    pub format: ImageFormat,
}

impl std::fmt::Debug for ReferenceImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReferenceImage")
            .field("bytes", &self.bytes.len())
            .field("format", &self.format)
            .finish()
    }
}

/// Whether `models` has the model `request` names and it takes the
/// request's references: the failure that says why not, before anything
/// is sent, otherwise.
pub fn model_takes(models: &[ImageModel], request: &ImageRequest) -> Result<(), ProviderFailure> {
    let not_allowed =
        |detail: String| ProviderFailure::new(crate::ProviderFailureKind::NotAllowed, detail);
    let Some(model) = models
        .iter()
        .find(|model| model.id.model() == request.model)
    else {
        return Err(not_allowed(format!(
            "{} is not a picture model Bardo offers",
            request.model
        )));
    };
    if request.references.len() > model.max_references {
        return Err(not_allowed(format!(
            "{} takes at most {} reference pictures, and the request has {}",
            request.model,
            model.max_references,
            request.references.len()
        )));
    }
    Ok(())
}

/// What to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRequest {
    /// The model to draw with, as the provider names it: one of the
    /// generator's `models`.
    pub model: String,
    /// The whole description: subject, setting, style. Providers see one
    /// prompt at a time, with no memory of earlier ones.
    pub prompt: String,
    /// The image's shape: a frame of the video's format, or a portrait.
    pub shape: ImageShape,
    /// Images whose people the drawing keeps, in the order the prompt
    /// names them.
    pub references: Vec<ReferenceImage>,
}

/// A figure to draw with nothing behind it: a pose of a character's sheet
/// (#823), always tall (3:4) and at 1K.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureRequest {
    /// One of the generator's `models` that is offered for `figures`.
    pub model: String,
    /// Says nothing of what is behind the figure.
    pub prompt: String,
    /// What the figure is drawn from, in order.
    pub references: Vec<ReferenceImage>,
}

/// Whether `models` has the model `request` names, it draws figures with
/// nothing behind them and takes the request's references: the failure
/// that says why not, before anything is sent, otherwise.
pub fn draws_figure(models: &[ImageModel], request: &FigureRequest) -> Result<(), ProviderFailure> {
    let not_allowed =
        |detail: String| ProviderFailure::new(crate::ProviderFailureKind::NotAllowed, detail);
    let Some(model) = models
        .iter()
        .find(|model| model.id.model() == request.model && model.figures.is_some())
    else {
        return Err(not_allowed(format!(
            "{} draws no picture with a see-through ground",
            request.model
        )));
    };
    match request.references.len() > model.max_references {
        true => Err(not_allowed(format!(
            "{} takes at most {} reference pictures",
            request.model, model.max_references
        ))),
        false => Ok(()),
    }
}

/// The width and height of a PNG, JPEG or WebP file, read from its header;
/// `None` for anything else or a header cut short.
pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let be16 = |at: usize| {
        Some(u32::from(u16::from_be_bytes([
            *bytes.get(at)?,
            *bytes.get(at + 1)?,
        ])))
    };
    let le16 = |at: usize| {
        Some(u32::from(u16::from_le_bytes([
            *bytes.get(at)?,
            *bytes.get(at + 1)?,
        ])))
    };
    let le24 = |at: usize| {
        Some(u32::from_le_bytes([
            *bytes.get(at)?,
            *bytes.get(at + 1)?,
            *bytes.get(at + 2)?,
            0,
        ]))
    };
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        let be32 = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        return Some((be32(16)?, be32(20)?));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut at = 2;
        loop {
            if *bytes.get(at)? != 0xFF {
                return None;
            }
            let marker = *bytes.get(at + 1)?;
            match marker {
                // Fill byte before a marker.
                0xFF => at += 1,
                // Markers with no length.
                0x01 | 0xD0..=0xD9 => at += 2,
                // Start of frame: precision, height, width.
                0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                    return Some((be16(at + 7)?, be16(at + 5)?));
                }
                _ => at += 2 + usize::try_from(be16(at + 2)?).ok()?,
            }
        }
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return match bytes.get(12..16)? {
            b"VP8 " => Some((le16(26)? & 0x3FFF, le16(28)? & 0x3FFF)),
            b"VP8L" => {
                let b = bytes.get(21..25)?;
                let (b0, b1, b2, b3) = (
                    u32::from(b[0]),
                    u32::from(b[1]),
                    u32::from(b[2]),
                    u32::from(b[3]),
                );
                let width = 1 + (((b1 & 0x3F) << 8) | b0);
                let height = 1 + (((b3 & 0x0F) << 10) | (b2 << 2) | ((b1 & 0xC0) >> 6));
                Some((width, height))
            }
            b"VP8X" => Some((1 + le24(24)?, 1 + le24(27)?)),
            _ => None,
        };
    }
    None
}

/// Whether a PNG or WebP file says it carries transparency, read from its
/// header: a PNG with an alpha channel or a `tRNS` chunk, a WebP with its
/// alpha flag set. The pixels are not read, so a file that declares an
/// alpha channel and is opaque all over still counts. A JPEG never does.
pub fn image_declares_transparency(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        // Color types 4 (gray + alpha) and 6 (RGBA).
        if matches!(bytes.get(25), Some(4 | 6)) {
            return true;
        }
        // Other types say it with a `tRNS` chunk before the pixels.
        let mut at = 8;
        loop {
            let (Some(length), Some(kind)) = (bytes.get(at..at + 4), bytes.get(at + 4..at + 8))
            else {
                return false;
            };
            match kind {
                b"tRNS" => return true,
                b"IDAT" | b"IEND" => return false,
                _ => {}
            }
            let length = u32::from_be_bytes([length[0], length[1], length[2], length[3]]);
            // Length, type, data, checksum.
            let Some(next) = usize::try_from(length)
                .ok()
                .and_then(|length| at.checked_add(12)?.checked_add(length))
            else {
                return false;
            };
            at = next;
        }
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return match bytes.get(12..16) {
            // Extended: the alpha bit of the flags.
            Some(b"VP8X") => bytes.get(20).is_some_and(|flags| flags & 0x10 != 0),
            // Lossless: the bit after the 14-bit width and height.
            Some(b"VP8L") => bytes.get(24).is_some_and(|byte| byte & 0x10 != 0),
            _ => false,
        };
    }
    false
}

/// The frame shape a picture of these dimensions fits: vertical when it is
/// taller than wide, landscape otherwise.
pub fn shape_of(width: u32, height: u32) -> AspectRatio {
    if height > width {
        AspectRatio::Vertical
    } else {
        AspectRatio::Landscape
    }
}

/// The drawn image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedImage {
    pub bytes: Vec<u8>,
    pub format: ImageFormat,
    /// The model that drew it, as the provider names it.
    pub model: String,
    /// What the provider counted: the prompt in, any reasoning out, and
    /// the image apart, since it is priced apart. Cost tracking builds on
    /// it.
    pub usage: Metered,
}

/// Draws images in the shape asked for. Calls the network and blocks, so
/// it runs inside a job.
pub trait ImageGenerator: Send + Sync {
    fn provider(&self) -> Provider;

    /// The models it offers, the provider's default first.
    fn models(&self) -> Vec<ImageModel>;

    /// The models it offered once and the provider no longer serves, each
    /// with the offered model that takes its place.
    fn retired(&self) -> Vec<RetiredImageModel> {
        Vec::new()
    }

    /// Draws `request` with `request.model`. A model the generator does not
    /// offer, or more references than the model takes, fails before
    /// anything is sent.
    fn generate(
        &self,
        key: &ApiKey,
        request: &ImageRequest,
    ) -> Result<GeneratedImage, ProviderFailure>;

    /// Draws a figure with nothing behind it (#823), with a model that is
    /// offered for `figures`; any other fails before anything is sent. A refusal
    /// that started nothing is sent once more here, and nowhere else
    /// (ADR-0072).
    fn draw_figure(
        &self,
        _key: &ApiKey,
        request: &FigureRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        Err(ProviderFailure::new(
            crate::ProviderFailureKind::NotAllowed,
            format!(
                "{} draws no picture with a see-through ground",
                request.model
            ),
        ))
    }
}

impl<T: ImageGenerator + ?Sized> ImageGenerator for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn models(&self) -> Vec<ImageModel> {
        (**self).models()
    }

    fn retired(&self) -> Vec<RetiredImageModel> {
        (**self).retired()
    }

    fn generate(
        &self,
        key: &ApiKey,
        request: &ImageRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        (**self).generate(key, request)
    }

    fn draw_figure(
        &self,
        key: &ApiKey,
        request: &FigureRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        (**self).draw_figure(key, request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_come_from_mime_types() {
        assert_eq!(ImageFormat::from_mime("image/png"), Some(ImageFormat::Png));
        assert_eq!(
            ImageFormat::from_mime("Image/JPEG; q=1"),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            ImageFormat::from_mime("image/webp"),
            Some(ImageFormat::Webp)
        );
        assert_eq!(ImageFormat::from_mime("text/plain"), None);
        assert_eq!(ImageFormat::Jpeg.extension(), "jpg");
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Webp] {
            assert_eq!(ImageFormat::from_mime(format.mime()), Some(format));
        }
    }

    fn model(provider: Provider, id: &str) -> ImageModel {
        ImageModel {
            id: ImageModelRef::new(provider, id).unwrap(),
            name: ModelName::new("Nano Banana", id, ""),
            max_references: 14,
            figures: None,
        }
    }

    #[test]
    fn model_refs_are_checked_like_clip_models() {
        assert_eq!(
            ImageModelRef::new(Provider::Gemini, "  "),
            Err(ClipModelError::Required)
        );
        assert_eq!(
            ImageModelRef::new(Provider::Gemini, "a b"),
            Err(ClipModelError::HasSpaces)
        );
        assert_eq!(
            ImageModelRef::new(Provider::Gemini, &"x".repeat(101)),
            Err(ClipModelError::TooLong)
        );
        let id = ImageModelRef::new(Provider::Gemini, " gemini-3-pro-image ").unwrap();
        assert_eq!(id.model(), "gemini-3-pro-image");
        assert_eq!(id.to_string(), "gemini:gemini-3-pro-image");
    }

    #[test]
    fn the_channels_choice_leads_then_the_default_then_the_catalogs_first() {
        let models = vec![
            model(Provider::Gemini, "gemini-3.1-flash-image"),
            model(Provider::Gemini, "gemini-3-pro-image"),
            model(Provider::OpenAi, "gpt-image-2.6-flare/medium"),
        ];
        let retired = vec![RetiredImageModel {
            id: ImageModelRef::new(Provider::Gemini, "gemini-3-pro-image-preview").unwrap(),
            name: "Nano Banana Pro Preview".to_owned(),
            replacement: models[1].id.clone(),
        }];
        let in_force = |channel: Option<&ImageModelRef>, default: Option<&ImageModelRef>| {
            picture_model_in_force(&models, &retired, channel, default)
                .map(|now| now.model.id.clone())
        };
        assert_eq!(in_force(None, None), Ok(models[0].id.clone()));
        assert_eq!(
            in_force(None, Some(&models[2].id)),
            Ok(models[2].id.clone())
        );
        assert_eq!(
            in_force(Some(&models[1].id), Some(&models[2].id)),
            Ok(models[1].id.clone())
        );
        // A retired choice reads as its replacement, as its provider names it.
        assert_eq!(
            in_force(None, Some(&retired[0].id)),
            Ok(models[1].id.clone())
        );
        // A choice nobody offers is the caller's to ask about: no other
        // model takes its place, not even the default.
        let gone = ImageModelRef::new(Provider::OpenAi, "gpt-image-1").unwrap();
        assert_eq!(
            in_force(Some(&gone), Some(&models[2].id)),
            Err(gone.clone())
        );
        assert_eq!(in_force(None, Some(&gone)), Err(gone));
    }

    #[test]
    fn a_retired_model_is_read_as_its_replacement() {
        let models = vec![
            model(Provider::Gemini, "gemini-3.1-flash-image"),
            model(Provider::Gemini, "gemini-3-pro-image"),
        ];
        let retired = vec![RetiredImageModel {
            id: ImageModelRef::new(Provider::Gemini, "gemini-3-pro-image-preview").unwrap(),
            name: "Nano Banana Pro Preview".into(),
            replacement: models[1].id.clone(),
        }];
        let offered = current_image_model(&models, &retired, &models[0].id).unwrap();
        assert_eq!(offered.model, &models[0]);
        assert_eq!(offered.replaces, None);

        let gone = current_image_model(&models, &retired, &retired[0].id).unwrap();
        assert_eq!(gone.model, &models[1]);
        assert_eq!(gone.replaces, Some(&retired[0]));

        // A model nobody offers or replaces is not swapped for another.
        let unknown = ImageModelRef::new(Provider::Gemini, "imagen-9").unwrap();
        assert_eq!(current_image_model(&models, &retired, &unknown), None);
        // Nor is one of the same name at another provider.
        let elsewhere = ImageModelRef::new(Provider::Claude, "gemini-3-pro-image").unwrap();
        assert_eq!(current_image_model(&models, &retired, &elsewhere), None);
    }

    #[test]
    fn a_request_fits_only_an_offered_model_and_its_references() {
        let models = vec![model(Provider::Gemini, "gemini-3.1-flash-image")];
        let reference = ReferenceImage {
            bytes: vec![1],
            format: ImageFormat::Png,
        };
        let mut request = ImageRequest {
            model: "gemini-3.1-flash-image".into(),
            prompt: "a lighthouse".into(),
            shape: ImageShape::Portrait,
            references: vec![reference; 14],
        };
        assert_eq!(model_takes(&models, &request), Ok(()));
        request.references.push(request.references[0].clone());
        let failure = model_takes(&models, &request).unwrap_err();
        assert_eq!(failure.kind, crate::ProviderFailureKind::NotAllowed);
        assert!(failure.detail.contains("at most 14"), "{}", failure.detail);
        request.model = "imagen-9".into();
        let failure = model_takes(&models, &request).unwrap_err();
        assert!(failure.detail.contains("imagen-9"), "{}", failure.detail);
    }

    #[test]
    fn shapes_have_their_ratio() {
        assert_eq!(ImageShape::from(AspectRatio::Vertical).code(), "9:16");
        assert_eq!(ImageShape::from(AspectRatio::Landscape).code(), "16:9");
        assert_eq!(ImageShape::Portrait.code(), "2:3");
    }
}

#[cfg(test)]
mod dimension_tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0]);
        bytes
    }

    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        // An APP0 segment to skip, then a fill byte and a baseline frame.
        bytes.extend([0xFF, 0xE0, 0x00, 0x04, 0x4A, 0x46]);
        bytes.extend([0xFF, 0xFF, 0xC0, 0x00, 0x11, 0x08]);
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes
    }

    #[test]
    fn reads_png_and_jpeg_headers() {
        assert_eq!(image_dimensions(&png(1536, 2752)), Some((1536, 2752)));
        assert_eq!(image_dimensions(&jpeg(1920, 1080)), Some((1920, 1080)));
    }

    #[test]
    fn reads_the_three_kinds_of_webp() {
        let riff = |chunk: &[u8], body: &[u8]| {
            let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
            bytes.extend(chunk);
            bytes.extend([0, 0, 0, 0]);
            bytes.extend(body);
            bytes
        };
        // Lossy: frame tag and start code, then 14-bit width and height.
        let mut lossy = vec![0, 0, 0, 0x9D, 0x01, 0x2A];
        lossy.extend(1080u16.to_le_bytes());
        lossy.extend(1920u16.to_le_bytes());
        assert_eq!(image_dimensions(&riff(b"VP8 ", &lossy)), Some((1080, 1920)));
        // Lossless: signature, then width-1 and height-1 in 14 bits each.
        let (w, h) = (1920u32 - 1, 1080u32 - 1);
        let packed = w | (h << 14);
        let mut lossless = vec![0x2F];
        lossless.extend(packed.to_le_bytes());
        assert_eq!(
            image_dimensions(&riff(b"VP8L", &lossless)),
            Some((1920, 1080))
        );
        // Extended: flags, then width-1 and height-1 in 24 bits each.
        let mut extended = vec![0, 0, 0, 0];
        extended.extend(&(1080u32 - 1).to_le_bytes()[..3]);
        extended.extend(&(1920u32 - 1).to_le_bytes()[..3]);
        assert_eq!(
            image_dimensions(&riff(b"VP8X", &extended)),
            Some((1080, 1920))
        );
    }

    /// A PNG of `color_type`, with a `tRNS` chunk before its pixels when
    /// asked.
    fn png_of(color_type: u8, transparency_chunk: bool) -> Vec<u8> {
        let mut bytes = png(800, 800);
        bytes[25] = color_type;
        // The header's checksum.
        bytes.extend([0; 4]);
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            bytes.extend((data.len() as u32).to_be_bytes());
            bytes.extend(kind);
            bytes.extend(data);
            bytes.extend([0; 4]);
        };
        chunk(b"PLTE", &[0; 6]);
        if transparency_chunk {
            chunk(b"tRNS", &[0]);
        }
        chunk(b"IDAT", &[0; 3]);
        chunk(b"IEND", &[]);
        bytes
    }

    #[test]
    fn a_png_says_it_is_transparent_by_its_alpha_channel_or_a_trns_chunk() {
        assert!(image_declares_transparency(&png_of(6, false)), "RGBA");
        assert!(image_declares_transparency(&png_of(4, false)), "gray+alpha");
        assert!(!image_declares_transparency(&png_of(2, false)), "RGB");
        assert!(!image_declares_transparency(&png_of(3, false)), "palette");
        assert!(
            image_declares_transparency(&png_of(3, true)),
            "palette+tRNS"
        );
        assert!(image_declares_transparency(&png_of(2, true)), "RGB+tRNS");
        // A header cut short, or a chunk whose length runs off the file.
        assert!(!image_declares_transparency(&png_of(2, true)[..40]));
        let mut broken = png_of(2, false);
        broken[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(!image_declares_transparency(&broken));
    }

    #[test]
    fn a_webp_says_it_is_transparent_by_its_alpha_flag() {
        let riff = |chunk: &[u8], body: &[u8]| {
            let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
            bytes.extend(chunk);
            bytes.extend([0, 0, 0, 0]);
            bytes.extend(body);
            bytes
        };
        assert!(image_declares_transparency(&riff(
            b"VP8X",
            &[0x10, 0, 0, 0]
        )));
        assert!(!image_declares_transparency(&riff(
            b"VP8X",
            &[0x2C, 0, 0, 0]
        )));
        let lossless = |alpha: u32| {
            let packed = 799 | (799 << 14) | (alpha << 28);
            let mut body = vec![0x2F];
            body.extend(packed.to_le_bytes());
            riff(b"VP8L", &body)
        };
        assert!(image_declares_transparency(&lossless(1)));
        assert!(!image_declares_transparency(&lossless(0)));
        assert!(!image_declares_transparency(&riff(b"VP8 ", &[0; 10])));
        assert!(!image_declares_transparency(&jpeg(800, 800)));
        assert!(!image_declares_transparency(b"GIF89a"));
    }

    #[test]
    fn anything_else_has_no_dimensions() {
        assert_eq!(image_dimensions(b"GIF89a"), None);
        assert_eq!(image_dimensions(&png(10, 10)[..18]), None);
        assert_eq!(image_dimensions(&[0xFF, 0xD8, 0xFF]), None);
    }

    #[test]
    fn taller_than_wide_is_vertical() {
        assert_eq!(shape_of(1080, 1920), AspectRatio::Vertical);
        assert_eq!(shape_of(1920, 1080), AspectRatio::Landscape);
        assert_eq!(shape_of(1024, 1024), AspectRatio::Landscape);
    }
}
