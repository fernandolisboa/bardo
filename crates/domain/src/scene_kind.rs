//! What a scene shows and how its picture is made (#278, ADR-0040):
//! drawn by the image generator as every other scene, or composed by
//! Bardo from one of the product's own images. A scene of any plan whose
//! dossier has approved media or declared imports may also be *found*
//! (#444, ADR-0056 point 9): it shows a picture or a stretch of footage
//! from the dossier's media as it is. Every other scene is drawn.

use std::time::Duration;

use crate::{
    AspectRatio, MediaAssetId, ProductImage, ProductImageId, ProductImageKind, ProductLayout,
    ShotColor, ShotLook, StretchLimit, frame_time, min_length,
};

/// What one scene of an ad is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SceneKind {
    /// A picture the image generator draws from the scene's prompt.
    #[default]
    Drawn,
    /// The product being used, drawn. Only for a product with a photo.
    ProductInUse,
    /// The product's own image, composed by Bardo over a backdrop. Only
    /// for a product with an image.
    ProductShot,
    /// The ad's last picture, over the call to action.
    EndCard,
    /// A picture or footage of the dossier's media, shown as it is (#444).
    /// Never in an ad, which has no dossier.
    Found,
    /// Drawn by Bardo on the computer from its composition, in the
    /// video's graphics, as a clip whose elements enter on the narration's
    /// words (#472, ADR-0057). In any video, an ad's included, by hand
    /// only: an ad's planner is never offered it.
    Composed,
    /// Written by a text model as one page and filmed by a browser on the
    /// computer (#741, ADR-0066). In any video but an ad.
    Custom,
    /// Drawn by the user's own Blender on the computer (#735, ADR-0067). In
    /// any video but an ad.
    ThreeD,
}

impl SceneKind {
    pub const ALL: [SceneKind; 8] = [
        SceneKind::Drawn,
        SceneKind::ProductInUse,
        SceneKind::ProductShot,
        SceneKind::EndCard,
        SceneKind::Found,
        SceneKind::Composed,
        SceneKind::Custom,
        SceneKind::ThreeD,
    ];

    /// Stable name: stored in the database and asked of the planner.
    pub fn code(self) -> &'static str {
        match self {
            SceneKind::Drawn => "drawn",
            SceneKind::ProductInUse => "product_in_use",
            SceneKind::ProductShot => "product_shot",
            SceneKind::EndCard => "end_card",
            SceneKind::Found => "found",
            SceneKind::Composed => "composed",
            SceneKind::Custom => "custom",
            SceneKind::ThreeD => "3d",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.code() == code.trim())
    }
}

/// The images of an ad's product as its scenes may use them: each one's
/// id and what it shows, in the product's order. A product with no image
/// has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProductPictures(Vec<(ProductImageId, ProductImageKind)>);

impl ProductPictures {
    pub fn new(images: Vec<(ProductImageId, ProductImageKind)>) -> Self {
        Self(images)
    }

    pub fn of(images: &[ProductImage]) -> Self {
        Self(images.iter().map(|image| (image.id, image.kind)).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Each image's id and what it shows, in the product's order.
    pub fn images(&self) -> &[(ProductImageId, ProductImageKind)] {
        &self.0
    }

    /// The product's first image: what a product shot shows when no
    /// other is named.
    pub fn first(&self) -> Option<ProductImageId> {
        self.0.first().map(|(id, _)| *id)
    }

    /// The image at `position`, from 0, in the product's order.
    pub fn at(&self, position: usize) -> Option<ProductImageId> {
        self.0.get(position).map(|(id, _)| *id)
    }

    pub fn has(&self, image: ProductImageId) -> bool {
        self.0.iter().any(|(id, _)| *id == image)
    }

    /// Whether a scene of the product's ad may be of `kind`: a product
    /// shot needs an image, and the product in use a photo, since a
    /// screen is only ever shown as it is. An ad has no dossier, so no
    /// found scene. A composed scene is the user's to make by hand
    /// ([`crate::ScenePlan::set_scene_composed`]), never the ad planner's,
    /// so its plan request, schema and kind lines stay as they were.
    pub fn allows(&self, kind: SceneKind) -> bool {
        match kind {
            SceneKind::Drawn | SceneKind::EndCard => true,
            SceneKind::ProductShot => !self.0.is_empty(),
            SceneKind::ProductInUse => self.0.iter().any(|(_, kind)| kind.is_photo()),
            SceneKind::Found | SceneKind::Composed | SceneKind::Custom | SceneKind::ThreeD => false,
        }
    }

    /// The kinds a scene of the product's ad may be.
    pub fn allowed(&self) -> Vec<SceneKind> {
        SceneKind::ALL
            .into_iter()
            .filter(|kind| self.allows(*kind))
            .collect()
    }
}

/// A scene's picture as Bardo composed it from a product image: a file
/// in the project folder. It never came from a model and never goes to
/// one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedShot {
    /// The file's name in the project folder.
    pub file: String,
    /// The product image it shows; none for an end card of text (#281).
    pub image: Option<ProductImageId>,
    /// The end card design it shows, by its fingerprint; none for a
    /// product shot.
    pub card: Option<String>,
    /// The frame's shape it was composed for.
    pub aspect: AspectRatio,
    /// The look it was composed in (#285); `None` for a picture made
    /// before looks, which is composed again.
    pub look: Option<ShotLook>,
    /// The layout its image was set in (#320): a look names none until
    /// the user picks one, so it follows the image's kind and whether it
    /// is cut out, and both may change after the picture was made. `None`
    /// for a picture that shows no image, and for one made before layouts
    /// were recorded, which is composed again.
    pub layout: Option<ProductLayout>,
    /// Tones of the product's image, for the user to build a backdrop
    /// from.
    pub tones: Vec<ShotColor>,
}

/// The clip Bardo made for a composed scene (#472): a file in the project
/// folder, and what it was made for. It never came from a model and never
/// goes to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedClip {
    /// The file's name in the project folder.
    pub file: String,
    /// The fingerprint of what it was made from
    /// ([`crate::composed_fingerprint`]): a scene that wants another reads
    /// *To compose*.
    pub fingerprint: String,
    /// The frame's shape it was drawn in.
    pub aspect: AspectRatio,
    /// How long it runs.
    pub length: Duration,
}

/// What a found scene shows (#444): a found asset or a declared import of
/// its project, a picture or footage, and for footage where it plays from
/// and how it fits a scene longer than what is left of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundShot {
    /// The media asset it shows.
    pub asset: MediaAssetId,
    /// The asset's file in the project folder.
    pub file: String,
    /// The footage's whole length; `None` for a picture.
    pub footage: Option<Duration>,
    /// Where the footage plays from, in its own time; zero for a picture.
    pub in_point: Duration,
    /// The channel's stretch limit when the footage was placed, under its
    /// *stretch* fit (ADR-0033); `None` under *cover*, whose footage holds
    /// its last frame instead.
    pub stretch: Option<StretchLimit>,
}

impl FoundShot {
    /// A picture, shown for the whole scene.
    pub fn picture(asset: MediaAssetId, file: impl Into<String>) -> Self {
        Self {
            asset,
            file: file.into(),
            footage: None,
            in_point: Duration::ZERO,
            stretch: None,
        }
    }

    /// Footage `length` long, played from its start, fitted under
    /// `stretch` when it is shorter than its scene.
    pub fn footage(
        asset: MediaAssetId,
        file: impl Into<String>,
        length: Duration,
        stretch: Option<StretchLimit>,
    ) -> Self {
        Self {
            asset,
            file: file.into(),
            footage: Some(length),
            in_point: Duration::ZERO,
            stretch,
        }
    }

    pub fn is_footage(&self) -> bool {
        self.footage.is_some()
    }

    /// The latest in point: a frame before the footage's end.
    pub fn last_in_point(&self) -> Duration {
        self.footage.map_or(Duration::ZERO, |length| {
            frame_time(crate::frame_at(length)).saturating_sub(min_length())
        })
    }

    /// The shot with its in point at `at`, on a frame and within the
    /// footage; a picture has none.
    pub fn with_in_point(mut self, at: Duration) -> Self {
        self.in_point = match self.footage {
            Some(_) => frame_time(crate::nearest_frame(at)).min(self.last_in_point()),
            None => Duration::ZERO,
        };
        self
    }

    /// How much of the footage is left from its in point.
    pub fn left(&self) -> Duration {
        self.footage
            .map_or(Duration::ZERO, |length| {
                length.saturating_sub(self.in_point)
            })
            .max(min_length())
    }

    /// How long the footage plays over a scene of `scene`: what is left of
    /// it, or under a stretch limit the scene and a handle after it,
    /// slowed as far as the limit goes. Past that it holds its last frame,
    /// as any clip shorter than its scene does.
    pub fn played_over(&self, scene: Duration) -> Duration {
        let left = self.left();
        match self.stretch {
            Some(limit) if scene > left => {
                (scene + crate::SceneClip::STRETCH_HANDLE).min(limit.longest_of(left))
            }
            _ => left,
        }
    }

    /// Whether the footage ends before a scene of `scene` does, so the cut
    /// holds its last frame: *Footage shorter than the scene*.
    pub fn holds_over(&self, scene: Duration) -> bool {
        self.is_footage() && self.played_over(scene) < scene
    }
}

/// A scene's kind cannot change that way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SceneKindError {
    #[error("the plan has no scene {0}")]
    NoSuchScene(usize),
    /// The product's pictures do not allow the kind.
    #[error("the product's images do not allow a scene of kind {}", .0.code())]
    NotAllowed(SceneKind),
    /// Only the last scene is the end card.
    #[error("only the last scene can be the end card")]
    NotLast,
    /// The image named is not one of the product's.
    #[error("the product has no such image")]
    NoSuchImage,
    /// Only a scene Bardo composes has a product shot's look.
    #[error("the scene is not a product shot")]
    NotComposed,
    /// Only a found scene of footage has an in point.
    #[error("the scene shows no found footage")]
    NotFootage,
}

/// What changing a scene's kind leaves to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KindChange {
    /// Nothing changed.
    Same,
    /// The scene is composed now: its picture is made at once, free.
    Compose,
    /// The scene is drawn now. `needs_image` when it has no drawn image
    /// to go back to, so a paid drawing is the user's to ask for.
    /// `dropped` is the composed picture it no longer shows.
    Drawn {
        needs_image: bool,
        dropped: Option<ComposedShot>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pictures(kinds: &[ProductImageKind]) -> ProductPictures {
        ProductPictures::new(
            kinds
                .iter()
                .map(|kind| (ProductImageId::new(), *kind))
                .collect(),
        )
    }

    #[test]
    fn kinds_keep_their_codes() {
        for kind in SceneKind::ALL {
            assert_eq!(SceneKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(
            SceneKind::from_code(" product_shot "),
            Some(SceneKind::ProductShot)
        );
        assert_eq!(SceneKind::from_code("hero"), None);
        assert_eq!(SceneKind::default(), SceneKind::Drawn);
    }

    #[test]
    fn a_product_allows_the_kinds_its_images_can_show() {
        let none = pictures(&[]);
        assert_eq!(none.allowed(), [SceneKind::Drawn, SceneKind::EndCard]);
        assert_eq!(none.first(), None);

        let screens = pictures(&[ProductImageKind::Screen, ProductImageKind::Screen]);
        assert_eq!(
            screens.allowed(),
            [SceneKind::Drawn, SceneKind::ProductShot, SceneKind::EndCard],
            "a screen is never drawn in use"
        );

        let mixed = pictures(&[ProductImageKind::Screen, ProductImageKind::Photo]);
        assert_eq!(
            mixed.allowed(),
            SceneKind::ALL[..4],
            "an ad has no found scene, and its planner no composed one"
        );
        assert!(!mixed.allows(SceneKind::Composed));
        assert_eq!(mixed.first(), mixed.at(0));
        assert!(mixed.has(mixed.at(1).unwrap()));
        assert!(!mixed.has(ProductImageId::new()));
        assert_eq!(mixed.at(2), None);
    }

    #[test]
    fn found_footage_plays_from_its_in_point_and_stretches_within_its_limit() {
        let ms = Duration::from_millis;
        let asset = MediaAssetId::new();
        let picture = FoundShot::picture(asset, "a.jpg").with_in_point(ms(2_000));
        assert_eq!(
            picture.in_point,
            Duration::ZERO,
            "a picture has no in point"
        );
        assert!(!picture.holds_over(ms(9_000)));

        let footage = FoundShot::footage(asset, "a.mp4", ms(10_000), None);
        assert_eq!(
            footage.clone().with_in_point(ms(4_010)).in_point,
            frame_time(120)
        );
        assert_eq!(
            footage.clone().with_in_point(ms(60_000)).in_point,
            footage.last_in_point(),
            "never past its last frame"
        );
        let late = footage.clone().with_in_point(ms(6_000));
        assert_eq!(late.left(), ms(4_000));
        assert_eq!(late.played_over(ms(5_000)), ms(4_000), "cover holds");
        assert!(late.holds_over(ms(5_000)));
        assert!(!late.holds_over(ms(4_000)));

        let stretched = FoundShot::footage(asset, "a.mp4", ms(10_000), Some(StretchLimit::new(40)))
            .with_in_point(ms(6_000));
        assert_eq!(
            stretched.played_over(ms(5_000)),
            ms(5_500),
            "slowed to the scene and its handle"
        );
        assert!(!stretched.holds_over(ms(5_000)));
        assert_eq!(
            stretched.played_over(ms(7_000)),
            ms(5_600),
            "no slower than its limit"
        );
        assert!(stretched.holds_over(ms(7_000)));
        assert_eq!(stretched.played_over(ms(3_000)), ms(4_000));
    }
}
