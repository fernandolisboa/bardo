//! The icons Bardo draws: gpui-kit's default set plus the few Lucide icons
//! the navigation and the project stages need, embedded like the rest, and
//! Bardo's own mark (`brand`).

use std::borrow::Cow;

use bardo_app::Destination;
pub use gpui_kit::assets::IconName as Lucide;
use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Result, SharedString};

icon_assets!(
    Extra,
    [
        Archive,
        ArrowRightFromLine,
        ArrowRightToLine,
        Box,
        CalendarClock,
        ChevronsLeft,
        ChevronsRight,
        Circle,
        CircleDollarSign,
        CircleQuestionMark,
        Code,
        Clapperboard,
        Compass,
        Contrast,
        Film,
        Image,
        KeyRound,
        Languages,
        LayoutGrid,
        LayoutTemplate,
        Library,
        Lightbulb,
        Link,
        List,
        ListChecks,
        Lock,
        Maximize2,
        Menu,
        Mic,
        NotebookText,
        MonitorPlay,
        Package,
        Palette,
        PanelRightClose,
        PanelRightOpen,
        Pencil,
        Route,
        TrendingUp,
        Users,
        ScanEye,
        Scissors,
        Send,
        Share2,
        ShieldCheck,
        Sparkles,
        Table,
        TextAlignStart,
        TextSearch,
        Trash,
        Tv,
        Webcam,
        X,
    ]
);

/// The default icons and Bardo's extra ones.
pub struct BardoAssets;

impl AssetSource for BardoAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(file) = crate::brand::asset(path) {
            return Ok(Some(file));
        }
        match Extra.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(Extra.list(path)?);
        paths.extend(crate::brand::list(path));
        Ok(paths)
    }
}

/// The icon of a navigation's entry, by its first place: the place named
/// as the entry gives it, so *Ideas* has one icon everywhere (#879).
pub fn entry(home: Destination) -> Lucide {
    destination(match home {
        Destination::Research => Destination::Themes,
        home => home,
    })
}

pub fn destination(place: Destination) -> Lucide {
    match place {
        Destination::Overview => Lucide::LayoutDashboard,
        Destination::Research => Lucide::Compass,
        Destination::Themes => Lucide::Lightbulb,
        Destination::Products => Lucide::Package,
        Destination::Performance => Lucide::TrendingUp,
        Destination::Videos => Lucide::Clapperboard,
        Destination::Highlights => Lucide::Scissors,
        Destination::World => Lucide::Users,
        Destination::Styles => Lucide::Palette,
        Destination::Narrators => Lucide::User,
        Destination::Templates => Lucide::LayoutTemplate,
        Destination::Channels => Lucide::Tv,
        Destination::Accounts => Lucide::Link,
        Destination::Library => Lucide::Library,
        Destination::Jobs => Lucide::List,
        Destination::Costs => Lucide::CircleDollarSign,
        Destination::Guide => Lucide::BookOpen,
        Destination::Settings => Lucide::Settings,
    }
}
