//! The accessibility tree of a real window, for the tests (issue #529).
//!
//! GPUI builds the tree only while something listens, and its test window
//! never does. This platform's window listens from the start and keeps each
//! tree it is given, read as Windows reads it: [`Tree`] is what a screen
//! reader, or a driver of Bardo's window, finds.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::accesskit::{Rect, Role, TreeUpdate};
use gpui_kit::{
    A11yCallbacks, AnyWindowHandle, App, Application, ApplicationHandle, Bounds, Entity,
    HeadlessAtlas, Pixels, PlatformInputHandler, Point, Render, RequestFrameOptions, Size,
    TestDispatcher, Window, WindowBounds, WindowOptions,
};

/// One node of the tree.
#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) role: Role,
    /// What Windows gives as its name, or as that of the box it is in or of
    /// the words in it, for what the library gives no name of its own.
    pub(crate) name: Option<String>,
    /// The names of the boxes it is in, the outermost first.
    pub(crate) within: Vec<String>,
    pub(crate) bounds: Bounds<Pixels>,
    /// Whether the keyboard can stop on it.
    pub(crate) focusable: bool,
    /// Whether it can be pressed.
    pub(crate) pressed: bool,
    /// Where the code makes it.
    pub(crate) made_at: String,
}

type Frame = Box<dyn FnMut(RequestFrameOptions)>;
type Resized = Box<dyn FnMut(Size<Pixels>, f32)>;

#[derive(Default)]
struct Shared {
    size: Cell<Size<Pixels>>,
    frame: RefCell<Option<Frame>>,
    resized: RefCell<Option<Resized>>,
    input: RefCell<Option<PlatformInputHandler>>,
    heard: RefCell<Option<A11yCallbacks>>,
    tree: RefCell<Option<TreeUpdate>>,
    atlas: Arc<HeadlessAtlas>,
}

mod quiet;
use quiet::Quiet;

/// A real Bardo window and its tree.
pub(crate) struct Heard {
    /// Never dropped: GPUI's own fields keep a hold on each other, which its
    /// tests take for a leak as the app goes.
    pub(crate) app: ManuallyDrop<ApplicationHandle>,
    dispatcher: TestDispatcher,
    window: Rc<Shared>,
    handle: Option<AnyWindowHandle>,
}

impl Heard {
    pub(crate) fn new() -> Self {
        let dispatcher = TestDispatcher::new(0);
        let window = Rc::new(Shared::default());
        let platform = Quiet::new(dispatcher.clone(), window.clone());
        Self {
            app: ManuallyDrop::new(
                Application::with_platform(Rc::new(platform)).run_embedded(|_| {}),
            ),
            dispatcher,
            window,
            handle: None,
        }
    }

    /// Opens the one window, `size` large.
    pub(crate) fn open<V: Render>(
        &mut self,
        size: Size<Pixels>,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> Entity<V> {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(Point::default(), size))),
            ..WindowOptions::default()
        };
        let (handle, view) = (self.app)
            .update(|cx| gpui_kit::open_window(options, cx, build))
            .unwrap();
        self.handle = Some(handle);
        // Something listens from now on: as Windows says when a driver looks.
        if let Some(callbacks) = &*self.window.heard.borrow() {
            (callbacks.activation)();
        }
        self.settle();
        view
    }

    pub(crate) fn update<R>(&self, change: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let handle = self.handle.unwrap();
        (self.app)
            .update(|cx| handle.update(cx, |_, window, cx| change(window, cx)))
            .unwrap()
    }

    pub(crate) fn resize(&self, size: Size<Pixels>) {
        if self.window.size.replace(size) != size {
            let resized = self.window.resized.take();
            if let Some(mut resized) = resized {
                resized(size, 1.);
                self.window.resized.replace(Some(resized));
            }
        }
    }

    /// Draws until nothing asks for another frame, or enough of them.
    pub(crate) fn settle(&self) {
        for _ in 0..4 {
            self.dispatcher.run_until_parked();
            let frame = self.window.frame.take();
            if let Some(mut frame) = frame {
                frame(RequestFrameOptions {
                    require_presentation: true,
                    force_render: false,
                });
                self.window.frame.replace(Some(frame));
            }
        }
    }

    /// Everything in the last frame's tree, as Windows reads it.
    pub(crate) fn nodes(&self) -> Vec<Node> {
        let update = self.window.tree.borrow().clone().expect("a tree");
        let made = self.made_at();
        let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
        let tree = accesskit_consumer::Tree::new(update, true);
        let state = tree.state();
        let mut nodes = Vec::new();
        let mut open = vec![state.root()];
        while let Some(node) = open.pop() {
            open.extend(node.children());
            let data = node.data();
            let Rect { x0, y0, x1, y1 } = data.bounds().unwrap_or_default();
            // Windows takes a text's name from its value.
            let own = |node: &accesskit_consumer::Node| {
                let name = match node.label_comes_from_value() {
                    true => node.value(),
                    false => node.label(),
                };
                name.filter(|name| !name.trim().is_empty())
            };
            let around = std::iter::successors(node.parent(), |node| node.parent());
            let mut within: Vec<String> = around.filter_map(|node| own(&node)).collect();
            within.reverse();
            let name = own(&node).or_else(|| match node.role() {
                Role::Slider => node.parent().and_then(|node| own(&node)),
                Role::ListBoxOption => node.children().find_map(|node| own(&node)),
                _ => None,
            });
            let drawn = |at: f64| crate::kit::fixed(at as f32);
            let id = node.locate().0;
            nodes.push(Node {
                role: node.role(),
                name,
                within,
                bounds: Bounds::from_corners(
                    gpui_kit::point(drawn(x0), drawn(y0)),
                    gpui_kit::point(drawn(x1), drawn(y1)),
                ),
                focusable: data.supports_action(gpui_kit::AccessibleAction::Focus),
                pressed: data.supports_action(gpui_kit::AccessibleAction::Click),
                made_at: made.get(&id.0.to_string()).cloned().unwrap_or_default(),
            });
        }
        assert_eq!(nodes.len(), ids.len());
        nodes
    }

    /// Where the code makes each node, by its id.
    fn made_at(&self) -> std::collections::HashMap<String, String> {
        let json = self.update(|window, _| window.debug_a11y_tree_json());
        let json: serde_json::Value = serde_json::from_str(&json.unwrap()).unwrap();
        let nodes = json["nodes"].as_object().unwrap().values();
        nodes
            .map(|node| {
                let said = |key: &str| node[key].as_str().unwrap_or_default().to_owned();
                (
                    said("accesskit_id"),
                    format!("{} {}", said("source_location"), said("element_id")),
                )
            })
            .collect()
    }
}
