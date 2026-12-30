//! Accounts screen: the channels as a collection, and the picked channel's
//! network accounts as its inspector. The accounts panel holds the
//! behavior; this screen only picks the channel.

use std::rc::Rc;

use bardo_app::bardo_domain::{Channel, ChannelId};
use bardo_app::{Bardo, Destination, Text};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Entity, FocusHandle, SharedString, Window, div};

use crate::empties;
use crate::kit::{self, Tone};
use crate::leaving::{self, RecordForm as _};
use crate::network_accounts::NetworkAccountsPanel;
use crate::parts::{Collection, CollectionKind, Header, Inspector, PageRoom, ScreenParts, Tile};
use crate::shell::tr;
use crate::{guide, layout};

pub struct AccountsScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    bardo: Entity<Bardo>,
    channels: Vec<Channel>,
    load_failed: bool,
    channel: Option<ChannelId>,
    panel: Entity<NetworkAccountsPanel>,
    within: FocusHandle,
}

impl AccountsScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| NetworkAccountsPanel::new(bardo.clone(), window, cx));
        let mut screen = Self {
            list_keys: crate::parts::list_focus(cx),
            bardo,
            channels: Vec::new(),
            load_failed: false,
            channel: None,
            panel,
            within: cx.focus_handle(),
        };
        screen.reload(window, cx);
        screen
    }

    /// Re-reads the channels (made or renamed on the channels screen),
    /// keeping the picked one while it exists.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.bardo.read(cx).channels() {
            Ok(channels) => {
                self.channels = channels;
                self.load_failed = false;
            }
            Err(_) => {
                self.channels.clear();
                self.load_failed = true;
            }
        }
        let keep = self
            .channel
            .filter(|id| self.channels.iter().any(|channel| channel.id == *id));
        let pick = keep.or_else(|| self.channels.first().map(|channel| channel.id));
        self.pick(pick, window, cx);
    }

    /// The panel, which holds the form.
    pub fn form(&self) -> Entity<NetworkAccountsPanel> {
        self.panel.clone()
    }

    #[cfg(test)]
    pub(crate) fn shown_for_tests(&self) -> Option<ChannelId> {
        self.channel
    }

    #[cfg(test)]
    pub(crate) fn unsaved_for_tests(&self, cx: &App) -> bool {
        self.panel.read(cx).unsaved(cx)
    }

    /// Shows the accounts of `channel`, for a refusal about them.
    pub fn show(&mut self, channel: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        if self.channels.iter().any(|known| known.id == channel) {
            self.come_to(channel, window, cx);
        }
    }

    /// Puts the keyboard at the accounts shown, so that Tab goes to their
    /// first button: after a refusal that led here.
    pub fn focus_accounts(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.channel.is_some() {
            window.focus(&self.within, cx);
        }
    }

    fn pick(&mut self, id: Option<ChannelId>, window: &mut Window, cx: &mut Context<Self>) {
        self.channel = id;
        let picked = id.and_then(|id| self.channels.iter().find(|channel| channel.id == id));
        let name = picked
            .map(|channel| SharedString::from(channel.details.name().to_owned()))
            .unwrap_or_default();
        let channel = picked.map(|channel| {
            (
                channel.id,
                channel.details.language(),
                channel.details.format(),
            )
        });
        self.panel
            .update(cx, |panel, cx| panel.set_channel(name, channel, window, cx));
        cx.notify();
    }

    /// Picks `id`, asking first where that would drop what was typed in an
    /// account of another channel.
    fn come_to(&mut self, id: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        if self.channel == Some(id) {
            return;
        }
        if !self.panel.read(cx).unsaved(cx) {
            self.pick(Some(id), window, cx);
            return;
        }
        let name = (self.channels.iter().find(|channel| channel.id == id))
            .map(|channel| SharedString::from(channel.details.name().to_owned()))
            .unwrap_or_default();
        let screen = cx.entity().downgrade();
        // The panel holds the form and asks; it goes on before the screen
        // hands it the other channel.
        let go = move |_: &mut NetworkAccountsPanel, window: &mut Window, cx: &mut Context<_>| {
            let screen = screen.clone();
            window.defer(cx, move |window, cx| {
                let _ = screen.update(cx, |this, cx| this.pick(Some(id), window, cx));
            });
        };
        self.panel.update(cx, |panel, cx| {
            leaving::ask(panel, Some(name), go, window, cx);
        });
    }

    /// Whether the channel shown has network accounts: the screen offers
    /// its tour only then.
    pub fn has_content(&self, cx: &App) -> bool {
        self.panel.read(cx).has_accounts()
    }

    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "accounts-channels");
        collection.tiles = self
            .channels
            .iter()
            .enumerate()
            .map(|(ix, channel)| {
                let id = channel.id;
                let mut tile = Tile::new(
                    ("accounts-channel", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.come_to(id, window, cx)
                    })),
                );
                tile.selected = self.channel == Some(id);
                tile.title = Some(SharedString::from(channel.details.name().to_owned()));
                tile.text = Some(tr(
                    self.bardo.read(cx),
                    Text::ContentLanguageName(channel.details.language()),
                ));
                tile
            })
            .collect();
        let bardo = self.bardo.read(cx);
        // Built only where it shows: its button leads the screen.
        if self.load_failed {
            collection.empty = Some(
                kit::notice(Tone::Danger, tr(bardo, Text::ChannelsNotLoaded), cx)
                    .into_any_element(),
            );
        } else if collection.tiles.is_empty() {
            let empty =
                empties::no_channel(bardo, Destination::Accounts, Text::ChannelsEmptyAccounts);
            collection.empty = Some(kit::empty_state(empty, cx).into_any_element());
        }
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }
}

impl Render for AccountsScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let collection = self.collection(cx);
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Accounts, cx);
        header.help.explain(
            tr(bardo, Text::ChannelAccountsHint),
            Some(guide::refs::ACCOUNTS_ONE),
        );
        let mut parts = ScreenParts::new(header);
        parts.collection = Some(collection);
        // The accounts are cards: they fill the window (#985).
        parts.room = PageRoom::Filled;
        parts.inspector = self.channel.is_some().then(|| {
            let mut inspector = Inspector::new(Vec::new());
            inspector.wide = vec![
                div()
                    .w_full()
                    .track_focus(&self.within)
                    .debug_selector(|| "accounts-shown".into())
                    .child(self.panel.clone())
                    .into_any_element(),
            ];
            inspector
        });
        parts.overlay = (self.panel).update(cx, |panel, cx| leaving::question(panel, cx));
        parts.scroll = Some(self.panel.read(cx).scroll());
        layout::screen(parts, cx)
    }
}
