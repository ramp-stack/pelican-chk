pub use chk;
use chk::messages::{ChatRoom, Message as ChatMessage};
pub use include_dir;
pub use moderation;
use moderation::filtering::MediaProgress;
pub use pelican_ui::{components, theme::{Color, Icons, Theme}};
pub use prism::Context as NativeContext;
pub use ramp;
pub use ramp::maverick_os::binary;
use prism::{Context, drawable::{Component, Drawable, Instruction, LayoutTree, Rect, text::Align}};
use prism::events::{ChangeHandler, DynEvent, ListenCallback, ListenFuture, OnChange, OnEvent, Timer, on_change, on_event};
use pelican_ui::components::{
    Alert, AspectRatioImage, Carousel, DataItem, MediaViewport, Message, MessageContent, MessageGroups,
    PlaybackState, PlaybackView, QRCode,
    QRCodeScanner, QrCodeFound, RadioSelector, SelectionInput, Selector, TextInput, ValueItem,
};
use pelican_ui::components::avatar::{Avatar, AvatarIconStyle, AvatarInput, AvatarSize};
use pelican_ui::components::button::{ActionData, IconButtonGroup, QuickActions};
use pelican_ui::components::list_item::{ListItem, ListItemInfoLeft, ListItemSection};
use pelican_ui::components::text::{Text, TextSize, TextStyle};
use pelican_ui::interface::{general::{Bumper, Header, Interface, Page}, navigation::RootInfo};
use ptsd::{Watch, avatar::AvatarContent, content::{Content, ContentBuilder, ContentChildren}};
use ptsd::display::Bin;
use ptsd::input::TextInputEvent;
pub use ptsd::invitations::Invitations;
use ptsd::layout::{Column, Offset, Padding, Size, Stack};
use ptsd::navigation::{AppPage, Flow, FlowEvent, NavigationChanged, NavigationEvent};
use ptsd::selection::{SelectionChange, SelectionEvent, SelectorItem};
use ptsd::utils::{Timestamp, TitleSubtitle};
use uuid::Uuid;

use std::{
    any::Any, cell::{Cell, RefCell}, collections::{HashMap, HashSet, hash_map::Entry}, fmt,
    hash::{DefaultHasher, Hash, Hasher}, ops::{Bound, Range}, pin::Pin, rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

type ReceiveValue = dyn Fn(&mut Context, Result<chk::Value, chk::ListItem>);
type MessageEntry = (ChatMessage, bool, u64, Option<Option<bool>>, Option<(chk::profile::Profile, Option<String>)>);
type MessageSnapshot = (u64, Rc<Vec<MessageEntry>>, Option<String>);
type MessageSource = (MessageSnapshot, Watch<MessageSnapshot>);
type RootsFn = fn(&chk::Context) -> Vec<chk::Root>;
type RootSource = (usize, RootsFn, Watch<u64>);
type InterfaceParts = (Interface, Vec<Watch<bool>>, Vec<Option<Watch<AvatarContent>>>);
type ActivitySource = (
    Box<dyn chk::DynInstances>, Option<chk::InstanceSnapshotFn>,
    HashMap<chk::Id, (Box<dyn chk::DynInstance>, Option<chk::Id>)>,
);
type PageLoader = dyn Fn(&mut Context) -> ActivityView;
type AvatarPresets = Rc<RefCell<HashMap<String, pelican_ui::Task<Vec<(String, AvatarContent)>>>>>;

#[macro_export]
macro_rules! run {
    ($app:ty) => {
        $crate::run!($app, |_| {});
    };
    ($app:ty, $setup:expr) => {
        impl $crate::ramp::prism::Application for $app {
            fn name() -> String {<$app as $crate::chk::App>::name()}
            fn new(ctx: &mut $crate::NativeContext) -> impl $crate::ramp::prism::drawable::Drawable {
                use $crate::include_dir;
                let setup: fn(&mut $crate::NativeContext) = $setup;
                setup(ctx);
                let assets = vec![include_dir::include_dir!("$CARGO_MANIFEST_DIR/resources")];
                $crate::Application::new::<$app>(ctx, &assets)
            }
        }
        $crate::ramp::run!($app);
    };
}

#[derive(Clone, Debug, Component)]
pub struct Application {
    layout: Stack,
    interface: Interface,
    #[skip] ready: Watch<bool>,
    #[skip] refresh: Watch<u64>,
    #[skip] air: Watch<u64>,
    #[skip] badges: Vec<Watch<bool>>,
    #[skip] avatars: Vec<Option<Watch<AvatarContent>>>,
    #[skip] link: Option<chk::link::DeviceLink>,
    #[skip] invitations: Option<Invitations<chk::Name>>,
    #[skip] app_links: Invitations<String>,
    #[skip] roots: RootsFn,
    #[skip] terms: fn() -> Option<Vec<(String, String)>>,
    #[skip] owner: chk::Name,
    #[skip] theme: Theme,
}

impl Application {
    pub fn theme(appearance: chk::Appearance, assets: &Vec<include_dir::Dir<'static>>) -> Theme {
        let mut theme = match appearance {
            chk::Appearance::Dark(color) => Theme::dark(
                assets, Color::from_canvas(prism::drawable::Color(color.r, color.g, color.b, color.a)),
            ),
            chk::Appearance::Light(color) => Theme::light(
                assets, Color::from_canvas(prism::drawable::Color(color.r, color.g, color.b, color.a)),
            ),
        };
        for (icon, asset) in [
            (Icons::Back, "left"), (Icons::Forward, "right"),
            (Icons::Cancel, "close"), (Icons::X, "close"),
            (Icons::Checkmark, "check"), (Icons::DownArrow, "down"),
            (Icons::Capture, "camera"), (Icons::Report, "warning"),
        ] {
            if theme.brand().svgs.contains_key(&format!("icons/{icon}")) {continue;}
            if let Some(svg) = theme.brand().svgs.get(&format!("icons/{asset}")).cloned() {
                theme.icons_mut().insert_svg(icon, svg);
            }
        }
        theme
    }

    pub fn new<A: chk::App>(ctx: &mut Context, assets: &Vec<include_dir::Dir<'static>>) -> Application {
        let theme = Application::theme(A::appearance(), assets);
        let hardware = ctx.hardware.downcast_ref::<ramp::hardware::Hardware>().unwrap().0.clone();
        if let Some(visibility) = ctx.resource::<chk::profile::ProfileVisibility>() {
            chk::Accounts::initialize(ctx.air.me(), &hardware, visibility);
        }
        let app = chk::Context::new(&ctx.air, hardware);
        if ctx.resource::<moderation::ModerationConfig>().is_some() {
            moderation::ModerationConfig::initialize(
                app.accounts.profiles().iter().map(|account| app.air_for(account)),
            );
        }
        ctx.air = app.air();
        ctx.set_resource(app.clone());
        ctx.set_resource(theme.clone());
        let (ready, refresh) = (Watch::shared(false), Watch::shared(0));
        let (roots, live) = Application::roots(&app, A::roots, A::terms(), ready.clone());
        let (interface, badges, avatars) = Application::interface(
            ctx, &theme, roots, live.then_some(A::roots as RootsFn), &refresh,
        );
        let invitations = ctx.resource::<Invitations<chk::Name>>();
        let app_links = Invitations::new(
            |url: String| url,
            |url| A::open_link(url).map(|_| url.to_string()),
            |ctx, url| {
                if let Some(action) = A::open_link(&url) {
                    let theme = ctx.resource::<Theme>().unwrap();
                    ActivityView::callback(action, None)(ctx, &theme);
                }
            },
        );
        let (incoming, contacts) = (app_links.clone(), invitations.clone());
        ctx.hardware.listen_app_links(move |url| {
            incoming.receive(url) || contacts.as_ref().is_some_and(|contacts| contacts.receive(url))
        });
        Application {
            layout: Stack::fill(), interface, ready, refresh,
            air: Application::watch(ctx.air.clone()), badges, avatars, link: None,
            invitations, app_links,
            roots: A::roots, terms: A::terms, owner: app.air().me(), theme,
        }
    }

    pub fn roots(
        app: &chk::Context, roots: RootsFn,
        terms: Option<Vec<(String, String)>>, mut ready: Watch<bool>,
    ) -> (Vec<chk::Root>, bool) {
        match terms.filter(|_| {
            !chk::profile::Profile::me(app).terms_of_service_accepted
        }) {
            Some(terms) => {
                ready.set(false);
                let content: Vec<_> = terms.into_iter().map(|(label, body)| {
                    chk::Display::data(label, body, Vec::new())
                }).collect();
                (vec![chk::Root::general("Terms", "info", false, chk::Activity::view(
                    Some(chk::Action::run("Agree and continue", move |ctx| {
                        chk::profile::Profile::accept_terms(ctx);
                        ready.clone().set(true);
                        Ok(chk::Outcome::None)
                    })),
                    None, None, None, move |_| ("Terms of Use".into(), content.clone()),
                ))], false)
            }
            None => (roots(app), true),
        }
    }

    pub fn interface(
        ctx: &mut Context, theme: &Theme, roots: Vec<chk::Root>,
        roots_source: Option<RootsFn>, refresh: &Watch<u64>,
    ) -> InterfaceParts {
        let app = ctx.resource::<chk::Context>().unwrap();
        let mut badges = Vec::new();
        let mut avatars = Vec::new();
        let roots = roots.into_iter().enumerate().map(|(index, root)| {
            let view = match root.activity {
                activity @ chk::Activity::Collect {..} => {
                    ActivityView::flow(ctx, theme, activity, true, None)
                }
                activity => {
                    let mut view = ActivityView::new(ctx, theme, activity, true, None);
                    view.root_source = roots_source.map(|source| (index, source, refresh.clone()));
                    Flow::new(vec![Box::new(view)], None)
                }
            };
            let page = Box::new(view);
            let badge = Watch::shared(root.badge);
            badges.push(badge.clone());
            match root.content {
                chk::Visual::Icon(icon) => {
                    avatars.push(None);
                    RootInfo::icon(ActivityView::icon(&icon), &root.label, page, badge)
                }
                chk::Visual::Identity(name) => {
                    let avatar = Watch::shared(ActivityView::identity_avatar(&app, name));
                    avatars.push(Some(avatar.clone()));
                    RootInfo::avatar(avatar, &root.label, page, badge)
                }
                chk::Visual::Image(image) => {
                    let avatar = Watch::shared(AvatarContent::Image(image));
                    avatars.push(Some(avatar.clone()));
                    RootInfo::avatar(avatar, &root.label, page, badge)
                }
            }
        }).collect();
        (Interface::new(ctx, theme, roots, None), badges, avatars)
    }

    pub fn watch_contract<C: chk::Contract>(
        air: chk::Air, on_new: Option<fn(&chk::Air, &chk::Instance<C>)>,
    ) -> Watch<u64> {
        let catalog = air.instances::<C>();
        let initial = catalog.list();
        if let Some(on_new) = on_new {
            for instance in initial.values() {on_new(&air, instance);}
        }
        Watch::new((air, initial, catalog, 0u64), async move |(air, known, catalog, tick)| {
            let mut missing = false;
            for (id, instance) in catalog.list() {
                if let Entry::Vacant(entry) = known.entry(id) {
                    if let Some(on_new) = on_new {on_new(air, &instance);}
                    entry.insert(instance);
                    missing = true;
                }
            }
            if missing {*tick += 1; return;}
            let arrived = {
                let mut waits = known.values_mut().map(|instance| {
                    Box::pin(async move {instance.next_snapshot().await; None})
                        as Pin<Box<dyn Future<Output = Option<chk::Instance<C>>>>>
                }).collect::<Vec<_>>();
                waits.push(Box::pin(async {Some(catalog.next().await)}));
                ChangeHandler::wait(&mut waits).await.flatten()
            };
            if let Some(instance) = arrived {
                if let Some(on_new) = on_new {on_new(air, &instance);}
                known.insert(instance.id(), instance);
            }
            *tick += 1;
        }, |(_, known, _, tick)| {
            for instance in known.values() {drop(instance.pending());}
            *tick
        })
    }

    pub fn watch(air: chk::Air) -> Watch<u64> {
        let watches = [
            Application::watch_contract::<ChatRoom>(air.clone(), Some(ChatRoom::on_received)),
            Application::watch_contract::<chk::profile::Profile>(air.clone(), None),
            Application::watch_contract::<chk::profile::PublicProfile>(air.clone(), None),
            Application::watch_contract::<chk::profile::Block>(air.clone(), None),
            Application::watch_contract::<chk::messages::Mute>(air, None),
        ];
        Watch::new((watches, 0u64), async |(watches, tick)| {
            {
                let mut waits = watches.iter_mut().map(|watch| {
                    Box::pin(async move {watch.changed().await;}) as Pin<Box<dyn Future<Output = ()>>>
                }).collect::<Vec<_>>();
                ChangeHandler::wait(&mut waits).await;
            }
            *tick += 1;
        }, |(_, tick)| *tick)
    }

    pub fn reload(&mut self, ctx: &mut Context, app: &chk::Context) {
        if ctx.resource::<moderation::ModerationConfig>().is_some() {
            moderation::ModerationConfig::initialize(
                app.accounts.profiles().iter().map(|account| app.air_for(account)),
            );
        }
        ctx.air = app.air();
        self.owner = ctx.air.me();
        self.air = Application::watch(ctx.air.clone());
        let (roots, live) = Application::roots(app, self.roots, (self.terms)(), self.ready.clone());
        (self.interface, self.badges, self.avatars) = Application::interface(
            ctx, &self.theme, roots, live.then_some(self.roots), &self.refresh,
        );
    }

    pub fn sync(&mut self, ctx: &mut Context) {
        let app = ctx.resource::<chk::Context>().unwrap();
        if self.owner != app.air().me() {
            self.reload(ctx, &app);
            return;
        }
        if let Some(link) = app.accounts.take_link() {self.link = Some(link);}
        let roots = (self.roots)(&app);
        if roots.len() == self.badges.len() {
            for ((badge, avatar), root) in self.badges.iter_mut().zip(&mut self.avatars).zip(roots) {
                if badge.value() != root.badge {badge.set(root.badge);}
                if let Some(avatar) = avatar {
                    let next = match root.content {
                        chk::Visual::Identity(name) => Some(ActivityView::identity_avatar(&app, name)),
                        chk::Visual::Image(image) => Some(AvatarContent::Image(image)),
                        chk::Visual::Icon(_) => None,
                    };
                    if let Some(next) = next && avatar.value() != next {avatar.set(next);}
                }
            }
        }
        let next = self.refresh.value() + 1;
        self.refresh.set(next);
    }
}

#[on_change(self.ready.changed())]
impl OnChange<bool> for Application {
    fn on_change(&mut self, ctx: &mut Context, ready: bool) {
        if !ready {return;}
        let app = ctx.resource::<chk::Context>().unwrap();
        self.reload(ctx, &app);
    }
}

#[on_change(self.air.changed())]
impl OnChange<u64> for Application {
    fn on_change(&mut self, ctx: &mut Context, _: u64) {self.sync(ctx);}
}

#[on_change(async {
    let Some(invitations) = &mut self.invitations else {return std::future::pending().await;};
    invitations.changed().await
})]
impl OnChange<ListenCallback<Invitations<chk::Name>>> for Application {
    fn on_change(&mut self, ctx: &mut Context, callback: ListenCallback<Invitations<chk::Name>>) {
        callback(self.invitations.as_mut().unwrap(), ctx);
    }
}

#[on_change(self.app_links.changed())]
impl OnChange<ListenCallback<Invitations<String>>> for Application {
    fn on_change(&mut self, ctx: &mut Context, callback: ListenCallback<Invitations<String>>) {
        callback(&mut self.app_links, ctx);
    }
}

#[on_change(async {
    let Some(link) = &mut self.link else {return std::future::pending().await;};
    link.next().await
})]
impl OnChange<Option<()>> for Application {
    fn on_change(&mut self, ctx: &mut Context, result: Option<()>) {
        let app = ctx.resource::<chk::Context>().unwrap();
        if let Some(link) = &self.link {
            if let Some((secret, visibility)) = link.credentials() {
                app.accounts.insert(&app, secret, visibility);
                link.complete();
                self.link = None;
                self.reload(ctx, &app);
                return;
            }
            if link.completed() {
                self.link = None;
                ctx.emit(NavigationEvent::Root(None));
                return;
            }
        }
        if result.is_none() {self.link = None;}
    }
}

#[on_event]
impl OnEvent<NavigationChanged> for Application {
    fn on(&mut self, ctx: &mut Context, event: NavigationChanged) -> Vec<Box<dyn DynEvent>> {
        self.sync(ctx);
        prism::events![event]
    }
}

#[derive(Clone)]
pub struct ActivityView {
    page: Page,
    activity: Option<chk::Activity>,
    items: Rc<RefCell<Vec<chk::Item>>>,
    refresh: Option<Vec<ActivitySource>>,
    theme: Theme,
    fields: Vec<(usize, Uuid)>,
    messages: Vec<(usize, MessageSource)>,
    root: bool,
    root_source: Option<RootSource>,
    utility_badge: Watch<bool>,
    image: Option<prism::hardware::Picked<prism::hardware::Image>>,
    video: Option<prism::hardware::Picked<prism::hardware::Media>>,
    picking_photo: Option<(Uuid, prism::hardware::Picked<prism::hardware::Image>)>,
    receive: Option<Rc<ReceiveValue>>,
    completed: Rc<RefCell<Option<chk::Outcome>>>,
    loading: Option<pelican_ui::task::LocalTask<Rc<PageLoader>>>,
    rendered: Cell<bool>,
    attachment: Rc<RefCell<Option<chk::Value>>>,
    hidden_composer: Option<Bumper>,
    composer_error: Option<String>,
}

impl ActivityView {
    pub fn media(
        progress: MediaProgress, mode: prism::hardware::PlaybackMode,
    ) -> Watch<(bool, bool, Option<PlaybackState>)> {
        Watch::new(progress, async |progress| {progress.next().await;}, move |progress| {
            let state = progress.snapshot();
            let ready = state.complete && !state.flagged && !state.failed;
            (!ready && !state.flagged, state.flagged, state.source.map(|source| PlaybackState {
                source: Some(source), available: state.approved,
                looping: ready && mode == prism::hardware::PlaybackMode::Loop,
                hidden: state.flagged, stopped: state.failed,
            }))
        })
    }

    pub fn new(
        _ctx: &mut Context, theme: &Theme, activity: chk::Activity, root: bool, receive: Option<Rc<ReceiveValue>>,
    ) -> ActivityView {
        let title = match &activity {
            chk::Activity::View {..} => "",
            chk::Activity::ViewAndEdit {title, ..} | chk::Activity::ViewAndInput {title, ..}
            | chk::Activity::Search {title, ..} => title,
            chk::Activity::Collect {steps, ..} => &steps.first().unwrap().0,
        };
        let header = if root {Header::home(theme, title, None)}
            else {Header::stack(theme, title, None)};
        let loading = {
            let (theme, activity, receive) = (theme.clone(), activity.clone(), receive.clone());
            pelican_ui::Task::defer(async move {
                Rc::new(move |ctx: &mut Context| {
                    ActivityView::build(ctx, &theme, activity.clone(), root, receive.clone())
                }) as Rc<PageLoader>
            })
        };
        ActivityView {
            page: Page::new(header, Content::new(
                Offset::Center, vec![],
                Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| false),
            ), None),
            activity: Some(activity), items: Rc::new(RefCell::new(vec![])), refresh: None,
            theme: theme.clone(), fields: vec![], messages: vec![], root, root_source: None,
            utility_badge: Watch::shared(false), image: None, video: None, picking_photo: None, receive,
            completed: Rc::default(),
            loading: Some(loading), rendered: Cell::new(false), attachment: Rc::new(RefCell::new(None)),
            hidden_composer: None, composer_error: None,
        }
    }

    pub fn deferred(
        theme: &Theme, header: Header, bumper: Option<Bumper>,
        loading: impl Future<Output = Rc<PageLoader>> + 'static,
    ) -> ActivityView {
        ActivityView {
            page: Page::new(header, Content::new(
                Offset::Center, vec![],
                Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true),
            ), bumper),
            activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
            theme: theme.clone(), fields: vec![], messages: vec![], root: false, root_source: None,
            utility_badge: Watch::shared(false), image: None, video: None, picking_photo: None, receive: None,
            completed: Rc::default(),
            loading: Some(pelican_ui::Task::defer(loading)), rendered: Cell::new(false),
            attachment: Rc::new(RefCell::new(None)), hidden_composer: None, composer_error: None,
        }
    }

    pub fn build(
        ctx: &mut Context, theme: &Theme, activity: chk::Activity, root: bool, receive: Option<Rc<ReceiveValue>>,
    ) -> ActivityView {
        let app = ctx.resource::<chk::Context>().unwrap();
        let refresh = match &activity {
            chk::Activity::View {instances, ..} | chk::Activity::ViewAndEdit {instances, ..} => {
                instances.as_ref().filter(|instances| !instances.is_empty()).map(|instances| {
                    instances.iter().map(|(catalog, snapshot)| {
                        let catalog = catalog.clone();
                        let known = catalog.list().into_iter().filter_map(|(id, instance)| {
                            let revision = match snapshot {
                                Some(snapshot) => Some(snapshot(instance.as_ref())?),
                                None => {drop(instance.pending()); None}
                            };
                            Some((id, (instance, revision)))
                        }).collect();
                        (catalog, snapshot.clone(), known)
                    }).collect()
                })
            }
            _ => None,
        };
        let view_content = match &activity {
            chk::Activity::View {content, ..} => Some(content(&app)),
            _ => None,
        };
        let view_items = view_content.as_ref().map(|(_, items)| items.as_slice());
        let items = Rc::new(RefCell::new(match &activity {
            chk::Activity::ViewAndEdit {items, ..} => items(&app),
            chk::Activity::Collect {steps, ..} => steps.first().unwrap().1.clone(),
            _ => Vec::new(),
        }));
        let scan_only = matches!(&activity, chk::Activity::Collect {..}) && {
            let items = items.borrow();
            let gets = ActivityView::questions(&activity, &items);
            gets.len() == 1 && matches!(gets[0], chk::Get::ScanQr {..})
        };
        let photo_only = matches!(&activity, chk::Activity::Collect {..}) && {
            let items = items.borrow();
            let gets = ActivityView::questions(&activity, &items);
            gets.len() == 1 && matches!(gets[0], chk::Get::Photo {..})
        };
        let confirmation = matches!(view_items,
            Some([chk::Display::Avatar {..}, chk::Display::Text(_)]));
        let media_only = matches!(view_items, Some([chk::Display::Photo(_) | chk::Display::Video(_)]));
        let mut fields = Vec::new();
        let mut messages = Vec::new();
        let mut children: Vec<Box<dyn Drawable>> = Vec::new();
        let attachment = Rc::new(RefCell::new(None));
        let (title, utility) = match &activity {
            chk::Activity::View {utility, ..} => (&view_content.as_ref().unwrap().0, utility.as_ref()),
            chk::Activity::ViewAndEdit {title, utility, ..}
            | chk::Activity::ViewAndInput {title, utility, ..} => (title, utility.as_ref()),
            chk::Activity::Search {title, ..} => (title, None),
            chk::Activity::Collect {steps, ..} => (&steps.first().unwrap().0, None),
        };
        let utility_raw = utility;
        let (utility, badge) = match utility {
            Some((icon, action, badge)) => (
                Some((ActivityView::icon(icon), ActivityView::callback(action.clone(), None))),
                *badge,
            ),
            None => (None, false),
        };
        let utility_badge = Watch::shared(badge);
        let room_id = match &activity {
            chk::Activity::ViewAndInput {content, ..} => content.iter().find_map(|display| match display {
                chk::Display::Messages {room, supplied: None, ..} => Some(*room),
                _ => None,
            }),
            _ => None,
        };
        let header = if root {
            Header::home_with_badge(theme, title, utility, utility_badge.clone())
        } else if let Some(room_id) = room_id {
            let app = ctx.resource::<chk::Context>().unwrap();
            ActivityView::room_header(theme, &app, room_id, utility_raw)
        } else {
            Header::stack_with_badge(theme, title, utility, utility_badge.clone())
        };
        match &activity {
            chk::Activity::View {..} => {
                let accounts = title == "Profiles";
                for display in view_items.unwrap() {
                    let (view, source) = match display {
                        chk::Display::Photo(image) if media_only => {
                            (Box::new(MediaViewport::new(image)) as Box<dyn Drawable>, None)
                        }
                        chk::Display::Text(text) if confirmation => {
                            (Box::new(Text::default(theme, text)) as Box<dyn Drawable>, None)
                        }
                        chk::Display::List {items, empty} if accounts => (
                            Box::new(ListItemSection::new(
                                theme, None, empty.clone(), ActivityView::list(ctx, theme, items.clone(), true),
                            )) as Box<dyn Drawable>,
                            None,
                        ),
                        _ => ActivityView::display(ctx, theme, display.clone()),
                    };
                    if let Some(source) = source {messages.push((children.len(), source));}
                    children.push(view);
                }
            }
            chk::Activity::ViewAndInput {content, ..} => {
                for display in content {
                    let (view, source) = ActivityView::display(ctx, theme, display.clone());
                    if let Some(source) = source {messages.push((children.len(), source));}
                    children.push(view);
                }
            }
            chk::Activity::Collect {..} => {
                let items = items.borrow();
                if scan_only {
                    let (get, value) = items.iter().find_map(|item| match item {
                        chk::Item::Edit(get, value) => Some((get, value)),
                        chk::Item::Display(_) => None,
                    }).unwrap();
                    let id = Uuid::new_v4();
                    fields.push((children.len(), id));
                    children.push(ActivityView::input(ctx, theme, id, get, Some(value), true, receive.clone()));
                    for item in &*items {
                        if let chk::Item::Display(display) = item {
                            if let chk::Display::Text(instructions) = display {
                                if !instructions.trim().is_empty() {
                                    children.push(Box::new(Text::linked(
                                        theme, instructions, TextSize::Md, TextStyle::Secondary, Align::Center, None, false,
                                    )));
                                }
                            } else {
                                let (view, source) = ActivityView::display(ctx, theme, display.clone());
                                if let Some(source) = source {messages.push((children.len(), source));}
                                children.push(view);
                            }
                        }
                    }
                } else {
                    let single = ActivityView::questions(&activity, &items).len() == 1;
                    for item in &*items {
                        children.push(match item {
                            chk::Item::Display(display) => {
                                let (view, source) = ActivityView::display(ctx, theme, display.clone());
                                if let Some(source) = source {messages.push((children.len(), source));}
                                view
                            }
                            chk::Item::Edit(get, value) => {
                                let id = Uuid::new_v4();
                                fields.push((children.len(), id));
                                ActivityView::input(ctx, theme, id, get, Some(value), single, None)
                            }
                        });
                    }
                }
            }
            chk::Activity::ViewAndEdit {..} => {
                for item in &*items.borrow() {
                    children.push(match item {
                        chk::Item::Display(display) => {
                            let (view, source) = ActivityView::display(ctx, theme, display.clone());
                            if let Some(source) = source {messages.push((children.len(), source));}
                            view
                        }
                        chk::Item::Edit(get, value) => {
                            let id = Uuid::new_v4();
                            fields.push((children.len(), id));
                            ActivityView::input(ctx, theme, id, get, Some(value), false, None)
                        }
                    });
                }
            }
            chk::Activity::Search {title, placeholder, ..} => {
                let placeholder = if title.trim().is_empty() {
                    placeholder.clone()
                } else {
                    format!("Search {}...", title.to_lowercase())
                };
                children.push(Box::new(TextInput::new(
                    theme, Uuid::new_v4(), None, None, Some(&placeholder), None, None,
                )));
                children.push(ActivityView::search_results(ctx, theme, &activity, ""));
            }
        }
        if matches!(activity, chk::Activity::Collect {..} | chk::Activity::ViewAndEdit {..}) {
            children.push(Box::new(Bin(Stack::default(), None::<Alert>)));
        }
        let composer = match &activity {
            chk::Activity::ViewAndInput {placeholder, solutions, ..} => {
                let submit = activity.clone();
                if let Some(room_id) = room_id {
                    Some(Bumper::input(
                        theme, placeholder, None,
                        move |ctx: &mut Context, draft: &mut ptsd::input::ComposerDraft| {
                            let app = ctx.resource::<chk::Context>().unwrap();
                            if let Some(issue) = ActivityView::chat_issue(&app, &ChatRoom::get(&app, room_id)) {
                                return Err(issue);
                            }
                            for (attachment, _) in &draft.attachments {
                                let value = match attachment {
                                    ptsd::media::SendEvent::Data(data) => chk::Value::Data(Some(data.clone())),
                                    ptsd::media::SendEvent::Gif(gif) => chk::Value::Gif(gif.url.clone()),
                                };
                                submit.submit(&app, &[value])?;
                            }
                            if !draft.text.trim().is_empty() {
                                submit.submit(&app, &[chk::Value::String(draft.text.clone())])?;
                            }
                            Ok(())
                        }, |_: &mut Context, text: &mut String| text.trim().is_empty(),
                    ))
                } else {
                    let mut bumper = Bumper::text_input(
                        theme, placeholder,
                        move |ctx: &mut Context, draft: &mut ptsd::input::ComposerDraft| {
                            submit.submit(&ctx.resource::<chk::Context>().unwrap(), &[chk::Value::String(draft.text.clone())])?;
                            draft.text.clear();
                            Ok(())
                        }, |_: &mut Context, text: &mut String| text.trim().is_empty(),
                    );
                    let id = bumper.message_bar().unwrap().field().id();
                    let received = attachment.clone();
                    let receive = Rc::new(move |ctx: &mut Context, value: Result<chk::Value, chk::ListItem>| {
                        let Ok(value) = value else {return;};
                        if let chk::Value::String(value) = value {ctx.emit(TextInputEvent::Set {id, value});}
                        else {*received.borrow_mut() = Some(value);}
                        ctx.emit(TextInputEvent::Refresh {id});
                    });
                    if !solutions.is_empty() {
                        children.push(Box::new(QuickActions::new(
                            theme, Offset::Start, solutions.iter().map(|action| ActionData {
                                label: ActivityView::button_label(action.label()),
                                active: ActivityView::action_active(action),
                                icon: ActivityView::action_icon(action),
                                on_click: ActivityView::solution(action.clone(), receive.clone()),
                            }).collect(),
                        )));
                    }
                    Some(bumper)
                }
            }
            _ => None,
        };
        let offset = match &activity {
            chk::Activity::ViewAndInput {..} => Offset::End,
            chk::Activity::View {..}
                if matches!(view_items, Some([chk::Display::QrCode {..}])) => Offset::Center,
            _ if scan_only || photo_only || confirmation || media_only => Offset::Center,
            _ => Offset::Start,
        };
        let validation = activity.clone();
        let validation_items = items.clone();
        let validation_theme = theme.clone();
        let positions = fields.clone();
        let content = Content::new(offset, children, Box::new(
            move |_: &mut Context, mut children: Vec<&mut Box<dyn Drawable>>| {
                let items = validation_items.borrow();
                let gets = ActivityView::questions(&validation, &items);
                let mut valid = true;
                let mut values = Vec::with_capacity(gets.len());
                for (get, (position, _)) in gets.iter().zip(&positions) {
                    let value = ActivityView::value(children[*position].as_mut(), get);
                    let result = chk::Get::validate_all(std::iter::once(*get), std::slice::from_ref(&value));
                    valid &= result == Ok(true);
                    ActivityView::input_error(&validation_theme, children[*position].as_mut(), get, result.err());
                    values.push(value);
                }
                valid && ActivityView::has_changes(&validation, &items, &values)
            },
        ));
        let bumper = match &activity {
            chk::Activity::View {primary, secondary, ..} => {
                let replace = !root && confirmation;
                let action = |action: &chk::Action| (
                    ActivityView::button_label(action.label()),
                    ActivityView::action_callback(
                        action.clone(), None, replace && matches!(action, chk::Action::Run {..}),
                    ),
                );
                match (root, primary.as_ref().map(action), secondary.as_ref().map(action)) {
                    (_, None, None) => None,
                    (false, Some((label, mut on_click)), secondary) => Some(Bumper::stack(
                        theme, Some(&label),
                        move |ctx: &mut Context, theme: &Theme| on_click(ctx, theme),
                        secondary, false,
                    )),
                    (_, primary, secondary) => Some(Bumper::home(theme, primary, secondary, false)),
                }
            }
            chk::Activity::Collect {..} if scan_only => None,
            chk::Activity::ViewAndEdit {..} if fields.is_empty() => None,
            chk::Activity::Collect {..} | chk::Activity::ViewAndEdit {..} => {
                let id = content.id();
                let label = match &activity {
                    chk::Activity::Collect {submit_label, ..} => submit_label.as_str(),
                    _ => "Save",
                };
                Some(Bumper::stack(
                    theme, Some(&ActivityView::button_label(label)),
                    move |ctx: &mut Context, _: &Theme| ctx.emit(TextInputEvent::Submit {id}), None, true,
                ))
            }
            chk::Activity::ViewAndInput {..} => composer,
            chk::Activity::Search {..} => None,
        };
        let (bumper, hidden_composer) = match room_id.and_then(|_| {
            messages.first().and_then(|(_, source)| source.0.2.as_deref())
        }) {
            Some(issue) => (Some(Bumper::alert(theme, issue, None)), bumper),
            None => (bumper, None),
        };
        ActivityView {
            page: if media_only {Page::edge_to_edge(header, content, bumper)}
                else {Page::new(header, content, bumper)},
            activity: Some(activity), items, refresh,
            theme: theme.clone(), fields, messages, root, root_source: None, utility_badge,
            image: None, video: None, picking_photo: None, receive, attachment, completed: Rc::default(),
            loading: None, rendered: Cell::new(true),
            hidden_composer, composer_error: None,
        }
    }

    pub fn questions<'a>(activity: &'a chk::Activity, items: &'a [chk::Item]) -> Vec<&'a chk::Get> {
        match activity {
            chk::Activity::Collect {..} | chk::Activity::ViewAndEdit {..} => items.iter().filter_map(|item| match item {
                chk::Item::Edit(get, _) => Some(get), chk::Item::Display(_) => None,
            }).collect(),
            _ => Vec::new(),
        }
    }

    pub fn same_value(a: &chk::Value, b: &chk::Value) -> bool {
        match (a, b) {
            (chk::Value::String(a), chk::Value::String(b))
            | (chk::Value::Gif(a), chk::Value::Gif(b)) => a == b,
            (chk::Value::Choice(a), chk::Value::Choice(b)) => a == b,
            (chk::Value::Select(a), chk::Value::Select(b)) => a == b,
            (chk::Value::Data(a), chk::Value::Data(b)) => match (a, b) {
                (None, None) => true,
                (Some(chk::Data::Text(a)), Some(chk::Data::Text(b))) => a == b,
                (Some(chk::Data::Image(a)), Some(chk::Data::Image(b))) => a == b,
                (Some(chk::Data::File(a)), Some(chk::Data::File(b))) => a == b,
                _ => false,
            },
            _ => false,
        }
    }

    pub fn has_changes(activity: &chk::Activity, items: &[chk::Item], values: &[chk::Value]) -> bool {
        if !matches!(activity, chk::Activity::ViewAndEdit {..}) {return true;}
        items.iter().filter_map(|item| match item {
            chk::Item::Edit(_, initial) => Some(initial),
            chk::Item::Display(_) => None,
        }).zip(values).any(|(initial, current)| !ActivityView::same_value(initial, current))
    }

    pub fn submit(&mut self, ctx: &mut Context) {
        let values = self.values();
        let activity = self.activity.as_ref().unwrap();
        let chk::Activity::ViewAndEdit {save, ..} = activity else {return;};
        if !ActivityView::has_changes(activity, &self.items.borrow(), &values) {return;}
        let app = ctx.resource::<chk::Context>().unwrap();
        let result = match activity.can_submit(&app, &values) {
            Ok(false) => return,
            Ok(true) => save(&app, &values),
            Err(error) => Err(error),
        };
        let failed = result.is_err();
        self.submission_error(result.err());
        if !failed {
            if self.root {
                self.refresh_root_now(ctx);
            } else {
                let mut saved = values.into_iter();
                for item in &mut *self.items.borrow_mut() {
                    if let chk::Item::Edit(_, initial) = item {*initial = saved.next().unwrap();}
                }
                self.page.content.refresh(ctx);
            }
            ctx.emit(NavigationChanged);
        }
    }

    pub fn refresh_root(&mut self, ctx: &mut Context) {
        if self.loading.is_some() {return;}
        if let Some((_, _, refresh)) = &mut self.root_source {refresh.value();}
        if self.refresh.is_none() && matches!(self.activity, Some(chk::Activity::View {..})) {
            self.refresh_root_now(ctx);
            return;
        }
        let Some((index, roots, _)) = self.root_source else {return;};
        let app = ctx.resource::<chk::Context>().unwrap();
        let Some(root) = (roots)(&app).into_iter().nth(index) else {return;};
        let badge = match root.activity {
            chk::Activity::View {utility, ..}
            | chk::Activity::ViewAndEdit {utility, ..}
            | chk::Activity::ViewAndInput {utility, ..} => utility.is_some_and(|(_, _, badge)| badge),
            chk::Activity::Collect {..} | chk::Activity::Search {..} => false,
        };
        if self.utility_badge.value() != badge {self.utility_badge.set(badge);}
    }

    pub fn refresh_root_now(&mut self, ctx: &mut Context) {
        let Some((index, roots, _)) = self.root_source else {return;};
        let app = ctx.resource::<chk::Context>().unwrap();
        let Some(root) = (roots)(&app).into_iter().nth(index) else {return;};
        let mut updated = ActivityView::build(ctx, &self.theme, root.activity, true, None);
        updated.page.content.1.retain_scroll_from(ctx, &self.page.content.1);
        self.page = updated.page;
        self.activity = updated.activity;
        self.items = updated.items;
        self.refresh = updated.refresh;
        self.fields = updated.fields;
        self.messages = updated.messages;
        self.utility_badge = updated.utility_badge;
        self.attachment = updated.attachment;
        self.hidden_composer = updated.hidden_composer;
        self.composer_error = updated.composer_error;
    }

    pub fn refresh_live(&mut self, ctx: &mut Context) {
        if self.loading.is_some() {return;}
        let mut changed = false;
        if let Some(sources) = &mut self.refresh {
            for (catalog, snapshot, known) in sources {
                let instances = catalog.list();
                changed |= snapshot.is_none();
                known.retain(|id, _| {
                    let present = instances.contains_key(id);
                    changed |= !present;
                    present
                });
                for (id, instance) in instances {
                    let revision = match snapshot {
                        Some(snapshot) => match snapshot(instance.as_ref()) {
                            Some(revision) => Some(revision),
                            None => {
                                changed |= known.remove(&id).is_some();
                                continue;
                            }
                        },
                        None => None,
                    };
                    match known.entry(id) {
                        Entry::Vacant(entry) => {
                            entry.insert((instance, revision));
                            changed = true;
                        }
                        Entry::Occupied(mut entry) => {
                            let (_, previous) = entry.get_mut();
                            changed |= *previous != revision;
                            *previous = revision;
                        }
                    }
                }
                for (instance, _) in known.values() {drop(instance.pending());}
            }
        }
        if !changed {return;}
        let Some(activity) = self.activity.clone() else {return;};
        match activity {
            chk::Activity::View {..} => {
                let mut updated = ActivityView::build(ctx, &self.theme, activity, self.root, None);
                updated.page.content.1.retain_scroll_from(ctx, &self.page.content.1);
                self.page = updated.page;
                self.activity = updated.activity;
                self.items = updated.items;
                self.fields = updated.fields;
                self.messages = updated.messages;
                self.utility_badge = updated.utility_badge;
                self.attachment = updated.attachment;
                self.hidden_composer = updated.hidden_composer;
                self.composer_error = updated.composer_error;
            }
            chk::Activity::ViewAndEdit {..} => {
                let build = match &activity {
                    chk::Activity::ViewAndEdit {items, ..} => items.clone(),
                    _ => unreachable!(),
                };
                let app = ctx.resource::<chk::Context>().unwrap();
                let next_items = build(&app);
                let same_shape = {
                    let prev = self.items.borrow();
                    prev.len() == next_items.len() && prev.iter().zip(&next_items).all(|(a, b)| {
                        matches!((a, b), (chk::Item::Display(_), chk::Item::Display(_))
                            | (chk::Item::Edit(..), chk::Item::Edit(..)))
                    })
                };
                if !same_shape {
                    let mut updated = ActivityView::build(ctx, &self.theme, activity, self.root, None);
                    updated.page.content.1.retain_scroll_from(ctx, &self.page.content.1);
                    self.page = updated.page;
                    self.activity = updated.activity;
                    self.items = updated.items;
                    self.fields = updated.fields;
                    self.messages = updated.messages;
                    self.utility_badge = updated.utility_badge;
                    self.attachment = updated.attachment;
                    self.hidden_composer = updated.hidden_composer;
                    self.composer_error = updated.composer_error;
                    return;
                }
                let current_values = self.values();
                let prev_items = std::mem::replace(&mut *self.items.borrow_mut(), next_items.clone());
                self.messages.clear();
                let mut field_index = 0;
                for (position, (old_item, new_item)) in prev_items.into_iter().zip(next_items).enumerate() {
                    match (old_item, new_item) {
                        (chk::Item::Display(_), chk::Item::Display(display)) => {
                            let (view, source) = ActivityView::display(ctx, &self.theme, display);
                            if let Some(source) = source {self.messages.push((position, source));}
                            self.page.content.1.children_mut()[position] = view;
                        }
                        (chk::Item::Edit(_, old_initial), chk::Item::Edit(get, new_initial)) => {
                            let current = &current_values[field_index];
                            let id = self.fields[field_index].1;
                            if ActivityView::same_value(current, &old_initial)
                                && !ActivityView::same_value(&old_initial, &new_initial)
                            {
                                self.page.content.1.children_mut()[position] = ActivityView::input(
                                    ctx, &self.theme, id, &get, Some(&new_initial), false, None,
                                );
                            }
                            field_index += 1;
                        }
                        _ => unreachable!(),
                    }
                }
                self.page.content.refresh(ctx);
            }
            _ => {}
        }
    }

    pub fn submission_error(&mut self, error: Option<String>) {
        self.page.content.1.children_mut().last_mut().unwrap()
            .downcast_mut::<Bin<Stack, Option<Alert>>>().unwrap().1 =
            error.map(|error| Alert::danger(&self.theme, &error, None));
    }

    pub fn show(ctx: &mut Context, theme: &Theme, activity: chk::Activity, receive: Option<Rc<ReceiveValue>>) {
        let flow = ActivityView::flow(ctx, theme, activity, false, receive);
        ctx.emit(NavigationEvent::push(flow));
    }

    pub fn flow(
        ctx: &mut Context, theme: &Theme, activity: chk::Activity, root: bool, receive: Option<Rc<ReceiveValue>>,
    ) -> Flow {
        let on_event = matches!(activity, chk::Activity::Collect {..})
            .then_some(ActivityView::collect_event as FlowEvent);
        let pages: Vec<Box<dyn AppPage>> = match activity {
            chk::Activity::Collect {steps, submit_label, finish} => {
                let count = steps.len();
                steps.into_iter().enumerate().map(|(index, step)| {
                    Box::new(ActivityView::new(ctx, theme, chk::Activity::Collect {
                        steps: vec![step],
                        submit_label: if index + 1 == count {submit_label.clone()} else {"Continue".into()},
                        finish: finish.clone(),
                    }, root && index == 0, receive.clone())) as Box<dyn AppPage>
                }).collect()
            }
            activity => vec![Box::new(ActivityView::new(ctx, theme, activity, root, receive))],
        };
        Flow::new(pages, on_event)
    }

    pub fn in_page(page: &mut dyn AppPage) -> &mut ActivityView {
        page.downcast_mut::<ActivityView>().unwrap()
    }

    pub fn values(&mut self) -> Vec<chk::Value> {
        let items = self.items.borrow();
        ActivityView::questions(self.activity.as_ref().unwrap(), &items).iter().zip(&self.fields)
            .map(|(get, (position, _))| {
                ActivityView::value(self.page.content.1.children_mut()[*position].as_mut(), get)
            }).collect()
    }

    pub fn collect_event(flow: &mut Flow, ctx: &mut Context, event: Box<dyn DynEvent>) -> Vec<Box<dyn DynEvent>> {
        let Some(TextInputEvent::Submit {id}) = event.downcast_ref() else {return vec![event];};
        let view = ActivityView::in_page(flow.current.as_mut().unwrap().as_mut());
        if view.loading.is_some() {return vec![];}
        if *id != view.page.content.id() && !view.fields.iter().any(|(_, field)| field == id) {
            return vec![event];
        }
        let completed = view.completed.borrow_mut().take();
        let complete = flow.index == flow.stored.len();
        let mut values = Vec::new();
        let valid = flow.stored.iter_mut().filter(|_| complete).chain(flow.current.iter_mut())
            .try_fold(true, |valid, page| {
                let view = ActivityView::in_page(page.as_mut());
                let answers = view.values();
                let allowed = completed.is_some() || view.activity.as_ref().unwrap()
                    .can_submit(&ctx.resource::<chk::Context>().unwrap(), &answers)?;
                values.extend(answers);
                Ok(valid && allowed)
            });
        let view = ActivityView::in_page(flow.current.as_mut().unwrap().as_mut());
        let allowed = valid == Ok(true);
        view.submission_error(valid.err());
        if !allowed {return vec![];}
        if !complete {
            ctx.emit(NavigationEvent::Next);
            return vec![];
        }
        let root = ActivityView::in_page(flow.stored.first_mut()
            .unwrap_or_else(|| flow.current.as_mut().unwrap()).as_mut()).root;
        let view = ActivityView::in_page(flow.current.as_mut().unwrap().as_mut());
        let chk::Activity::Collect {finish, ..} = view.activity.as_ref().unwrap() else {return vec![];};
        let outcome = match completed.map(Ok).unwrap_or_else(|| {
            finish(&ctx.resource::<chk::Context>().unwrap(), &values)
        }) {
            Ok(outcome) => outcome,
            Err(error) => {view.submission_error(Some(error)); return vec![];}
        };
        let theme = view.theme.clone();
        let receive = view.receive.clone();
        if let chk::Outcome::Pending(pending) = outcome {
            let completed = view.completed.clone();
            let submitted = view.page.content.id();
            let chk::Activity::Collect {steps, ..} = view.activity.as_ref().unwrap() else {unreachable!();};
            ActivityView::pending(ctx, &theme, &steps[0].0, pending, move |ctx, outcome| {
                *completed.borrow_mut() = Some(outcome);
                ctx.emit(TextInputEvent::Submit {id: submitted});
            });
            return vec![];
        }
        if root && !matches!(&outcome, chk::Outcome::Push(_)) {
            view.page.event(ctx, &LayoutTree::default(), Box::new(ptsd::events::TextInput::Focused(false)));
            flow.stored.insert(flow.index, flow.current.take().unwrap());
            let pages = flow.stored.drain(..).map(|mut page| {
                let view = ActivityView::in_page(page.as_mut());
                Box::new(ActivityView::new(
                    ctx, &view.theme, view.activity.as_ref().unwrap().clone(), view.root, view.receive.clone(),
                )) as Box<dyn AppPage>
            }).collect();
            *flow = Flow::new(pages, Some(ActivityView::collect_event));
        }
        match outcome {
            chk::Outcome::Pending(_) => unreachable!(),
            chk::Outcome::Push(next) => ActivityView::show(ctx, &theme, next, None),
            chk::Outcome::Open(next) if root => ActivityView::show(ctx, &theme, next, None),
            chk::Outcome::Open(next) => {
                let next = ActivityView::flow(ctx, &theme, next, false, None);
                ctx.emit(NavigationEvent::restart(next));
            }
            chk::Outcome::Back(count) => {
                for _ in 0..count {ctx.emit(NavigationEvent::Reset);}
            }
            chk::Outcome::Confirmation {title, message, avatar} => {
                let next = ActivityView::confirmation(ctx, &theme, title, message, avatar);
                let flow = Flow::new(vec![Box::new(next)], None);
                if root {ctx.emit(NavigationEvent::push(flow));}
                else {ctx.emit(NavigationEvent::restart(flow));}
            }
            chk::Outcome::Select(item) if receive.is_some() => {
                let receive = receive.unwrap();
                ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                    receive(ctx, Err(item.clone()));
                }));
            }
            chk::Outcome::Select(_) if !root => ctx.emit(NavigationEvent::Reset),
            chk::Outcome::Select(_) => {}
            chk::Outcome::None if receive.is_some() => {
                let receive = receive.unwrap();
                let value = values.remove(0);
                ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                    receive(ctx, Ok(value.clone()));
                }));
            }
            chk::Outcome::None if !root => ctx.emit(NavigationEvent::Reset),
            chk::Outcome::None => {}
        }
        vec![]
    }

    pub fn preview(ctx: &mut Context, theme: &Theme, value: &chk::Value) -> Box<dyn Drawable> {
        match value {
            chk::Value::Data(Some(chk::Data::Image(image))) => {
                Box::new(AspectRatioImage::new(image.clone(), 96.0))
            }
            chk::Value::Data(Some(chk::Data::Media(media))) => match media.video.dimensions() {
                Some(size) => Box::new(PlaybackView::player(theme, ctx.hardware.player(media.player()).unwrap(), size)),
                None => Box::new(pelican_ui::components::Icon::new(theme, Icons::Microphone, None, 48.0)),
            },
            chk::Value::Gif(url) => Box::new(pelican_ui::components::GifPlayer::thumbnail(
                theme, &ptsd::media::Gif {
                    id: url.clone(), url: url.clone(), width: 96, height: 96, preview: url.clone(),
                }, (96.0, 96.0),
            )),
            value => ActivityView::display(ctx, theme, chk::Display::Text(match value {
                chk::Value::String(text) | chk::Value::Data(Some(chk::Data::Text(text))) => text.clone(),
                chk::Value::Data(Some(chk::Data::File(path))) => path.display().to_string(),
                chk::Value::Choice(index) => index.to_string(),
                chk::Value::Select(selected) => selected.iter().map(chk::Id::to_string).collect::<Vec<_>>().join(", "),
                _ => String::new(),
            })).0,
        }
    }

    pub fn refresh_composer(&mut self, ctx: &mut Context) {
        let value = self.attachment.borrow().clone();
        let id = self.page.bumper.as_mut().unwrap().message_bar().unwrap().field().id();
        let preview = value.as_ref().map(|value| {
            let attachment = self.attachment.clone();
            Box::new(Bin(Column::start(8.0), vec![
                ActivityView::preview(ctx, &self.theme, value),
                Box::new(QuickActions::new(&self.theme, Offset::Start, vec![ActionData {
                    label: "Remove".into(), active: None, icon: Icons::Cancel,
                    on_click: Box::new(move |ctx: &mut Context, _: &Theme| {
                        attachment.borrow_mut().take();
                        ctx.emit(TextInputEvent::Refresh {id});
                    }),
                }])),
            ])) as Box<dyn Drawable>
        });
        let field = self.page.bumper.as_mut().unwrap().message_bar().unwrap().field();
        field.set_preview(preview);
        field.additional_value(ctx, value.is_some_and(|value| !value.is_empty()));
    }

    pub fn chat_issue(app: &chk::Context, room: &ChatRoom) -> Option<String> {
        let air = app.air();
        let me = air.me();
        if !room.members.contains(&me) {return Some(format!("You left {}.", room.title(app)));}
        if !room.is_accepted(app) {return Some("Accept this conversation before sending messages.".into());}
        if room.group.is_none() && let Some(contact) = room.members.iter().find(|name| **name != me)
            && room.members.iter().all(|name| *name == me || name == contact)
        {
            if chk::profile::Block::blocked(&air, me, *contact) {
                return Some(format!("You have blocked {}.", chk::profile::Profile::get(app, *contact).username));
            }
            if chk::profile::Block::blocked(&air, *contact, me) {
                return Some(format!("{} has blocked you.", chk::profile::Profile::get(app, *contact).username));
            }
        }
        None
    }

    pub fn refresh_chat_composer(&mut self, ctx: &mut Context) {
        let Some(chk::Activity::ViewAndInput {content, ..}) = &self.activity else {return;};
        let Some(room) = content.iter().find_map(|display| match display {
            chk::Display::Messages {room, supplied: None, ..} => Some(*room),
            _ => None,
        }) else {return;};
        let app = ctx.resource::<chk::Context>().unwrap();
        let restriction = ActivityView::chat_issue(&app, &ChatRoom::get(&app, room));
        if restriction.is_some() {self.composer_error = None;}
        if let Some(message) = restriction.as_ref().or(self.composer_error.as_ref()) {
            if self.hidden_composer.is_none() {
                let mut composer = self.page.bumper.take().unwrap();
                composer.message_bar().unwrap().deactivate(ctx);
                self.hidden_composer = Some(composer);
            }
            let id = self.hidden_composer.as_mut().unwrap().message_bar().unwrap().field().id();
            self.page.bumper = Some(Bumper::alert(&self.theme, message, restriction.is_none().then(|| ActionData {
                label: "Dismiss".into(), active: None, icon: Icons::Close,
                on_click: Box::new(move |ctx: &mut Context, _: &Theme| {
                    ctx.emit(ptsd::input::MessageBarEvent::DismissError(id));
                }),
            })));
        } else if let Some(composer) = self.hidden_composer.take() {
            self.page.bumper = Some(composer);
        }
    }

    pub fn submit_composer(&mut self, ctx: &mut Context) {
        let activity = self.activity.as_ref().unwrap();
        let app = ctx.resource::<chk::Context>().unwrap();
        let attachment = self.attachment.borrow().clone();
        let result = attachment.map_or(Ok(chk::Outcome::None), |value| activity.submit(&app, &[value]));
        let result = result.and_then(|_| {
            self.attachment.borrow_mut().take();
            let field = self.page.bumper.as_mut().unwrap().message_bar().unwrap().field();
            let text = field.value();
            if !text.trim().is_empty() {activity.submit(&app, &[chk::Value::String(text)])?;}
            field.set_value(ctx, "");
            Ok(())
        });
        self.page.bumper.as_mut().unwrap().message_bar().unwrap().field().error(result);
        self.refresh_composer(ctx);
    }
    pub fn actions(actions: Vec<(String, chk::Action)>, target: Option<Uuid>) -> Vec<ActionData> {
        actions.into_iter().map(|(icon, action)| ActionData {
            label: ActivityView::button_label(action.label()), active: ActivityView::action_active(&action),
            icon: ActivityView::icon(&icon), on_click: ActivityView::callback(action, target),
        }).collect()
    }

    pub fn button_label(label: &str) -> String {
        label.split_inclusive(char::is_whitespace).flat_map(|word| {
            let mut chars = word.chars();
            chars.next().unwrap().to_uppercase().chain(chars)
        }).collect()
    }

    pub fn identity_avatar(app: &chk::Context, name: chk::Name) -> AvatarContent {
        let profile = if name == app.air().me() {chk::profile::Profile::me(app)}
            else {chk::profile::Profile::get(app, name)};
        profile.avatar_image().map(AvatarContent::Image).unwrap_or_default()
    }

    pub fn account_avatar(app: &chk::Context, name: chk::Name) -> AvatarContent {
        match app.accounts.profiles().into_iter().find(|account| {
            account.secret.as_ref().map_or_else(|| app.base_name(), |secret| secret.name()) == name
        }) {
            Some(account) => {
                let air = app.air_for(&account);
                if account.visibility == chk::profile::ProfileVisibility::Public {
                    chk::profile::PublicProfile::own(&air);
                }
                chk::profile::Profile::for_air(&air, name)
                    .avatar_image().map(AvatarContent::Image).unwrap_or_default()
            }
            None => ActivityView::identity_avatar(app, name),
        }
    }

    pub fn profile_hash(profile: &chk::profile::Profile) -> u64 {
        let mut hasher = DefaultHasher::new();
        profile.username.hash(&mut hasher);
        if let Some(image) = profile.avatar_image() {
            image.dimensions.hash(&mut hasher);
            image.as_ref().hash(&mut hasher);
        }
        hasher.finish()
    }

    pub fn room_header_hash(app: &chk::Context, room: &ChatRoom, profiles: &mut HashMap<chk::Name, u64>) -> u64 {
        let mut hasher = DefaultHasher::new();
        room.title(app).hash(&mut hasher);
        room.group.is_some().hash(&mut hasher);
        if let Some(image) = room.group.as_ref().and_then(|group| group.photo.as_ref())
            .and_then(chk::media::Media::image)
        {
            image.dimensions.hash(&mut hasher);
            image.as_ref().hash(&mut hasher);
        }
        for &member in &room.members {
            profiles.entry(member).or_insert_with(|| {
                ActivityView::profile_hash(&chk::profile::Profile::get(app, member))
            }).hash(&mut hasher);
        }
        hasher.finish()
    }

    pub fn room_header(
        theme: &Theme, app: &chk::Context, room_id: chk::Id,
        utility: Option<&(String, chk::Action, bool)>,
    ) -> Header {
        let room = ChatRoom::get(app, room_id);
        let (profiles, avatar) = if room.is_group() {
            (Vec::new(), Some(room.avatar(app).map(AvatarContent::Image)
                .unwrap_or(AvatarContent::Icon(Icons::Group, AvatarIconStyle::Secondary))))
        } else {
            let me = app.air().me();
            let mut members: Vec<_> = room.members.iter().copied().filter(|&member| member != me).collect();
            if members.is_empty() {members.push(me);}
            (members.into_iter().map(|member| {
                let profile = chk::profile::Profile::get(app, member);
                pelican_ui::components::Profile {
                    pfp: profile.avatar_image().map(AvatarContent::Image).unwrap_or_default(),
                    username: profile.username, name: profile.name,
                }
            }).collect(), None)
        };
        Header::messaging_with_avatar(
            theme, room.title(app), profiles, avatar, 1,
            utility.map(|(_, action, _)| ActivityView::callback(action.clone(), None)),
        )
    }

    pub fn visual_avatar(app: &chk::Context, visual: &chk::Visual) -> AvatarContent {
        match visual {
            chk::Visual::Icon(icon) => AvatarContent::icon(ActivityView::icon(icon), AvatarIconStyle::Secondary),
            chk::Visual::Identity(name) => ActivityView::identity_avatar(app, *name),
            chk::Visual::Image(image) => AvatarContent::Image(image.clone()),
        }
    }

    pub fn list(ctx: &mut Context, theme: &Theme, items: Vec<chk::ListItem>, accounts: bool) -> ContentChildren {
        let app = ctx.resource::<chk::Context>().unwrap();
        let mut list = ContentChildren::recycled(items.into_iter().map(|item| {
            ActivityView::list_row(&app, theme, item, accounts)
        }).collect(), Column::start(16.0));
        list.expand(ctx);
        list
    }

    pub fn list_row(app: &chk::Context, theme: &Theme, item: chk::ListItem, accounts: bool) -> Box<dyn ContentBuilder> {
        let theme = theme.clone();
        let content = item.visual.as_ref().map(|visual| match visual {
            chk::Visual::Identity(name) if accounts => ActivityView::account_avatar(app, *name),
            visual => ActivityView::visual_avatar(app, visual),
        });
        Box::new(move |_: &mut Context, _: Range<usize>| {
            let flair = item.flair.as_ref().map(|(icon, tone)| {
                (ActivityView::icon(icon), ActivityView::tone_color(&theme, *tone))
            });
            let left = ListItemInfoLeft::new(
                &item.title, item.subtitle.as_deref(), None, flair,
            ).with_badge(item.badge);
            let avatar = content.clone().map(|content| Avatar::new(
                &theme, content, None, AvatarSize::Md, None,
            ));
            let mut on_click = item.action.clone().map(|action| ActivityView::callback(action, None));
            vec![Box::new(ListItem::new(
                &theme, avatar, left,
                item.secondary.as_ref().map(|value| TitleSubtitle::new(value, None)),
                None, item.action.is_some().then_some(Icons::Forward),
                move |ctx: &mut Context, theme: &Theme| {
                    if let Some(callback) = &mut on_click {callback(ctx, theme);}
                },
            )) as Box<dyn Drawable>]
        })
    }

    pub fn search_results(ctx: &mut Context, theme: &Theme, activity: &chk::Activity, query: &str) -> Box<dyn Drawable> {
        let app = ctx.resource::<chk::Context>().unwrap();
        Box::new(Bin(Column::start(24.0), activity.results(&app, query).into_iter()
            .map(|display| ActivityView::display(ctx, theme, display).0).collect::<Vec<_>>()))
    }

    pub fn display(ctx: &mut Context, theme: &Theme, display: chk::Display) -> (Box<dyn Drawable>, Option<MessageSource>) {
        (match display {
            chk::Display::Text(text) => Box::new(Text::linked(
                theme, &text, TextSize::Md, TextStyle::Primary, Align::Left, None, false,
            )),
            chk::Display::Actions(actions) => Box::new(IconButtonGroup::new(
                theme,
                actions.into_iter().map(|(icon, action)| (
                    ActivityView::icon(&icon), ActivityView::callback(action, None),
                )).collect(),
            )),
            chk::Display::Data {label, body, items, actions} => Box::new(DataItem::list(
                theme, &label, Some(&body), ActivityView::list(ctx, theme, items, false),
                Some(ActivityView::actions(actions, None)),
            )),
            chk::Display::Table {label, rows, actions} => Box::new(DataItem::table(
                theme, &label,
                ValueItem::collection(ctx, theme, rows.into_iter().map(|(title, data)| {
                    let data = match data.parse::<i64>() {
                        Ok(nanos) if matches!(title.as_str(), "Sent at" | "Received at") => {
                            Timestamp::from_i64(nanos).friendly()
                        }
                        _ => data,
                    };
                    ValueItem {title, data}
                }).collect()),
                (!actions.is_empty()).then(|| ActivityView::actions(actions, None)),
            )),
            chk::Display::Avatar {image, fallback, flair} => Box::new(Avatar::new(
                theme, image.map(AvatarContent::Image).unwrap_or_else(|| {
                    AvatarContent::icon(ActivityView::icon(&fallback), AvatarIconStyle::Secondary)
                }),
                flair.map(|(icon, tone)| (ActivityView::icon(&icon), ActivityView::tone(tone))),
                AvatarSize::Xxl, None,
            )),
            chk::Display::Photo(image) => {
                let width = (image.dimensions.0 as f32).min(ctx.window.area().size.0);
                Box::new(AspectRatioImage::new(image, width))
            }
            chk::Display::Video(media) => Box::new(PlaybackView::new(ctx, theme, media)),
            chk::Display::QrCode {data, instructions} => {
                let mut children: Vec<Box<dyn Drawable>> = vec![Box::new(QRCode::new(theme, &data))];
                if !instructions.trim().is_empty() {
                    children.push(Box::new(Text::linked(
                        theme, &instructions, TextSize::Md, TextStyle::Secondary, Align::Center, None, false,
                    )));
                }
                Box::new(Bin(Column::center(16.0), children))
            }
            chk::Display::List {items, empty} => Box::new(ListItemSection::new(
                theme, None, empty, ActivityView::list(ctx, theme, items, false),
            )),
            chk::Display::SectionedList {sections, empty} => {
                let app = ctx.resource::<chk::Context>().unwrap();
                let mut rows: Vec<Box<dyn ContentBuilder>> = Vec::new();
                for (label, items) in sections.into_iter().filter(|(_, items)| !items.is_empty()) {
                    let heading_theme = theme.clone();
                    rows.push(Box::new(move |_: &mut Context, _: Range<usize>| {
                        vec![Box::new(Text::new(
                            &heading_theme, &label, TextSize::Md, TextStyle::Heading, Align::Left, None,
                        )) as Box<dyn Drawable>]
                    }));
                    rows.extend(items.into_iter().map(|item| {
                        ActivityView::list_row(&app, theme, item, false)
                    }));
                }
                let mut rows = ContentChildren::recycled(rows, Column::start(16.0));
                rows.expand(ctx);
                Box::new(ListItemSection::new(theme, None, empty, rows))
            }
            chk::Display::Messages {room, messages: selected, supplied, on_select} => {
                if let Some((messages, group, show_info)) = supplied {
                    let entries = messages.into_iter().map(|(message, profile, status)| {
                        (message, true, ActivityView::profile_hash(&profile), None, Some((profile, status)))
                    }).collect();
                    return (
                        Box::new(ActivityView::message_list(
                            ctx, theme, None, Rc::new(entries), on_select, group, show_info,
                        )),
                        None,
                    );
                }
                let app = ctx.resource::<chk::Context>().unwrap();
                let group = ChatRoom::get(&app, room).is_group();
                let show_info = selected.is_none();
                let mut source = Watch::new(
                    RefCell::new((
                        Application::watch_contract::<ChatRoom>(app.air(), None),
                        Application::watch_contract::<chk::media::Media>(app.air(), None),
                        Application::watch_contract::<chk::profile::Profile>(app.air(), None),
                        Application::watch_contract::<chk::profile::PublicProfile>(app.air(), None),
                        Application::watch_contract::<chk::profile::Block>(app.air(), None),
                        Timer::default(),
                        HashMap::<chk::Id, Instant>::new(),
                        None::<MessageSnapshot>,
                    )),
                    async |source| {
                        let (rooms, media, profiles, public, blocks, timer, _, snapshot) = source.get_mut();
                        let mut waits: Vec<Pin<Box<dyn Future<Output = u64>>>> = vec![
                            Box::pin(rooms.next()), Box::pin(media.next()),
                            Box::pin(profiles.next()), Box::pin(public.next()),
                            Box::pin(blocks.next()),
                            Box::pin(async {timer.next().await; 0}),
                        ];
                        ChangeHandler::wait(&mut waits).await;
                        *snapshot = None;
                    },
                    move |source| {
                        let (rooms, media, profiles, public, blocks, timer, pending, snapshot) =
                            &mut *source.borrow_mut();
                        if let Some(snapshot) = snapshot {return snapshot.clone();}
                        rooms.value();
                        media.value();
                        profiles.value();
                        public.value();
                        blocks.value();
                        let media = app.air().instances::<chk::media::Media>().list();
                        let chat = ChatRoom::get(&app, room);
                        let confirmed = chat.confirmed_message_ids(&app);
                        let me = app.air().me();
                        let mut authors = HashMap::new();
                        let header = ActivityView::room_header_hash(&app, &chat, &mut authors);
                        let now = Instant::now();
                        let now_nanos = SystemTime::now().duration_since(UNIX_EPOCH)
                            .map_or(0, |duration| duration.as_nanos() as u64);
                        let delay = Duration::from_secs(2);
                        let mut next_wake: Option<Duration> = None;
                        let mut active = HashSet::new();
                        let entries = chat.messages(&app).into_iter()
                            .filter(|message| selected.as_ref().is_none_or(|ids| ids.contains(&message.id)))
                            .map(|message| {
                                let loaded = match &message.body {
                                    chk::messages::MessageContent::Media(id) => media.contains_key(id),
                                    _ => true,
                                };
                                let subject = match &message.body {
                                    chk::messages::MessageContent::MemberAdded(n)
                                    | chk::messages::MessageContent::MemberLeft(n) => *n,
                                    _ => message.author,
                                };
                                let sent = (message.author == me).then(|| {
                                    if confirmed.contains(&message.id) {return Some(true);}
                                    active.insert(message.id);
                                    let started = *pending.entry(message.id).or_insert_with(|| {
                                        let age = Duration::from_nanos(now_nanos.saturating_sub(message.timestamp));
                                        now.checked_sub(age).unwrap_or(now)
                                    });
                                    let elapsed = now.saturating_duration_since(started);
                                    if elapsed >= delay {
                                        Some(false)
                                    } else {
                                        let remaining = (delay - elapsed).max(Duration::from_millis(1));
                                        next_wake = Some(next_wake.map_or(remaining, |min| min.min(remaining)));
                                        None
                                    }
                                });
                                (message, loaded, *authors.entry(subject).or_insert_with(|| {
                                    ActivityView::profile_hash(&chk::profile::Profile::get(&app, subject))
                                }), sent, None)
                            })
                            .collect::<Vec<_>>();
                        pending.retain(|id, _| active.contains(id));
                        match next_wake {
                            Some(wait) => timer.reset(wait),
                            None => timer.cancel(),
                        }
                        *snapshot = Some((header, Rc::new(entries), ActivityView::chat_issue(&app, &chat)));
                        snapshot.as_ref().unwrap().clone()
                    },
                );
                let snapshot = source.value();
                let previous = snapshot.clone();
                return (
                    Box::new(ActivityView::message_list(ctx, theme, Some(room), snapshot.1, on_select, group, show_info)),
                    Some((previous, source)),
                );
            }
        }, None)
    }

    pub fn message_group_end(messages: &[MessageEntry], index: usize) -> bool {
        let (message, _, _, sent, supplied) = &messages[index];
        let Some((next, _, _, next_sent, next_supplied)) = messages.get(index + 1) else {return true;};
        matches!(message.body,
            chk::messages::MessageContent::MemberAdded(_) | chk::messages::MessageContent::MemberLeft(_),
        ) || matches!(next.body,
            chk::messages::MessageContent::MemberAdded(_) | chk::messages::MessageContent::MemberLeft(_),
        )
            || message.author != next.author
            || (*sent == Some(Some(false))) != (*next_sent == Some(Some(false)))
            || supplied.as_ref().map(|(_, status)| status) != next_supplied.as_ref().map(|(_, status)| status)
            || message.timestamp.abs_diff(next.timestamp) / 1_000_000_000 > 60
    }

    pub fn message_list(
        ctx: &mut Context, theme: &Theme, room: Option<chk::Id>, messages: Rc<Vec<MessageEntry>>,
        on_select: Option<chk::MessageActionFn>, group: bool, show_info: bool,
    ) -> ContentChildren {
        let theme = theme.clone();
        let entries = messages.iter().enumerate().map(|(index, (message, loaded, _, sent, supplied))| {
            let group_end = ActivityView::message_group_end(&messages, index);
            let show_info = show_info && group_end;
            let gap = if group_end && index + 1 < messages.len() {16.0} else {0.0};
            let (message, loaded, sent, supplied) = (message.clone(), *loaded, *sent, supplied.clone());
            let sending_media = matches!(sent, Some(None | Some(false)));
            let (theme, on_select) = (theme.clone(), on_select.clone());
            let build: Box<dyn ContentBuilder> = Box::new(move |ctx: &mut Context, _: Range<usize>| {
                let app = ctx.resource::<chk::Context>().unwrap();
                let (profile, status) = supplied.clone().unwrap_or_else(|| (
                    chk::profile::Profile::get(&app, message.author),
                    sent.flatten().map(|sent| if sent {"Sent"} else {"Sending..."}.into()),
                ));
                let body = match message.body.clone() {
                    chk::messages::MessageContent::Text(text) if supplied.is_some() => {
                        MessageContent::Data(chk::Data::Text(text))
                    }
                    chk::messages::MessageContent::Text(text) => match ptsd::media::Gif::pasted_url(&text) {
                        Some(url) => MessageContent::Gif(ptsd::media::Gif {
                            id: url.clone(), url: url.clone(), width: 200, height: 200, preview: url,
                        }),
                        None => MessageContent::Data(chk::Data::Text(text)),
                    },
                    chk::messages::MessageContent::Media(_) if sending_media => MessageContent::Sending,
                    chk::messages::MessageContent::Media(id) => match chk::media::Media::get(&app.air(), id) {
                        Some(data) => MessageContent::Data(data),
                        None => MessageContent::Data(chk::Data::Text(String::new())),
                    },
                    chk::messages::MessageContent::MemberAdded(name) => MessageContent::System(
                        if name == app.air().me() {"You were added".into()}
                        else {format!("{} was added", chk::profile::Profile::get(&app, name).username)}
                    ),
                    chk::messages::MessageContent::MemberLeft(name) => MessageContent::System(
                        if name == app.air().me() {"You left".into()}
                        else {format!("{} left", chk::profile::Profile::get(&app, name).username)}
                    ),
                };
                let visual = matches!(&body, MessageContent::Data(chk::Data::Image(_) | chk::Data::Media(_)));
                let (selected, on_select) = (message.clone(), on_select.clone());
                vec![Box::new(Bin(
                    Stack::new(Offset::Start, Offset::Start, Size::Fill, Size::Fit, Padding(0.0, 0.0, 0.0, gap)),
                    MessageGroups::new(ctx, &theme, vec![Message {
                        body, timestamp: Timestamp::from_u64(message.timestamp),
                        author: pelican_ui::components::Profile {
                            pfp: profile.avatar_image().map(AvatarContent::Image).unwrap_or_default(),
                            username: profile.username, name: profile.name,
                        },
                        status,
                        show_info,
                        media: (!loaded, false, None).into(),
                        on_click: Box::new(move |ctx: &mut Context, theme: &Theme| {
                            if let Some(on_select) = &on_select {
                                let app = ctx.resource::<chk::Context>().unwrap();
                                if visual && let Some(room) = room {
                                    let chat = ChatRoom::get(&app, room);
                                    let confirmed = chat.confirmed_message_ids(&app);
                                    let media = app.air().instances::<chk::media::Media>().list();
                                    let messages = chat.messages(&app).into_iter().filter_map(|message| {
                                        if !confirmed.contains(&message.id) {return None;}
                                        let chk::messages::MessageContent::Media(id) = &message.body else {return None;};
                                        let media = media.get(id)?.pending();
                                        matches!(media.bytes()[0], 1 | 2).then(|| (message, media.clone()))
                                    }).collect::<Vec<_>>();
                                    let Some(index) = messages.iter().position(|(message, _)| message.id == selected.id)
                                        else {return;};
                                    let (theme, on_select) = (theme.clone(), on_select.clone());
                                    let carousel = Carousel::new(ctx, messages.len(), index, move |ctx, index| {
                                        let (message, media) = &messages[index];
                                        let info = on_select(&ctx.resource::<chk::Context>().unwrap(), message.clone());
                                        let media = media.clone();
                                        Box::new(ActivityView::new(ctx, &theme, chk::Activity::view(
                                            None, None, Some(("info", info, false)), None,
                                            move |_| {
                                                let display = match media.data() {
                                                    Some(chk::Data::Image(image)) => Some(chk::Display::Photo(image.clone())),
                                                    Some(chk::Data::Media(video)) => Some(chk::Display::Video(video.clone())),
                                                    _ => None,
                                                };
                                                (
                                                    if media.bytes()[0] == 1 {"Photo"} else {"Video"}.into(),
                                                    display.into_iter().collect(),
                                                )
                                            },
                                        ), false, None)) as Box<dyn Drawable>
                                    });
                                    ctx.emit(NavigationEvent::push(Flow::new(vec![Box::new(carousel)], None)));
                                    return;
                                }
                                let action = on_select(&app, selected.clone());
                                ActivityView::callback(action, None)(ctx, theme);
                            }
                        }),
                    }], group, false),
                )) as Box<dyn Drawable>]
            });
            (1, vec![], Some(build))
        }).collect();
        ContentChildren::deferred(ctx, Offset::End, entries, Column::start(8.0))
    }

    pub fn refresh_messages(&mut self, ctx: &mut Context, index: usize, snapshot: MessageSnapshot) {
        let (header_hash, messages, issue) = snapshot;
        let (position, (prev_header, previous)) = (
            self.messages[index].0,
            (self.messages[index].1.0.0, self.messages[index].1.0.1.clone()),
        );
        let (display, utility) = match self.activity.as_ref().unwrap() {
            chk::Activity::View {content, ..} => {
                let app = ctx.resource::<chk::Context>().unwrap();
                (content(&app).1[position].clone(), None)
            }
            chk::Activity::ViewAndInput {content, utility, ..} => (content[position].clone(), utility.clone()),
            chk::Activity::ViewAndEdit {..} => match &self.items.borrow()[position] {
                chk::Item::Display(display) => (display.clone(), None),
                chk::Item::Edit(..) => return,
            },
            _ => return,
        };
        let chk::Display::Messages {room, messages: selected, supplied: None, on_select} = display else {return;};
        let app = ctx.resource::<chk::Context>().unwrap();
        if selected.is_none() && header_hash != prev_header {
            self.page.header = ActivityView::room_header(&self.theme, &app, room, utility.as_ref());
        }
        if selected.is_none() {ChatRoom::get(&app, room).mark_read(&app);}
        let entries = messages.clone();
        if messages != previous {
            let mut old = self.page.content.1.clone();
            self.page.content.1.children_mut()[position] = Box::new(ActivityView::message_list(
                ctx, &self.theme, Some(room), messages, on_select, ChatRoom::get(&app, room).is_group(), selected.is_none(),
            ));
            self.page.content.1.retain_scroll_from(ctx, &old);
            let scrolled = self.page.content.children.scroll() > 0.0;
            let old = old.children_mut()[position].downcast_mut::<ContentChildren>().unwrap();
            let current = self.page.content.1.children_mut()[position].downcast_mut::<ContentChildren>().unwrap();
            let showing = old.showing();
            if (scrolled || showing.end != old.total())
                && let Some(start) = previous[showing.clone()].iter()
                    .find_map(|(message, ..)| entries.iter().position(|(current, ..)| current.id == message.id))
            {
                current.load(ctx, start..(start + showing.len()).min(entries.len()));
            }
            let displayed = current.showing();
            for (offset, (row, entry)) in current.inner().iter_mut().zip(&entries[displayed.clone()]).enumerate() {
                if let Some(index) = previous[showing.clone()].iter().position(|previous| previous == entry) {
                    let (previous_index, current_index) = (showing.start + index, displayed.start + offset);
                    let previous_end = ActivityView::message_group_end(&previous, previous_index);
                    let current_end = ActivityView::message_group_end(&entries, current_index);
                    if previous_end == current_end && (!current_end
                        || (previous_index + 1 < previous.len()) == (current_index + 1 < entries.len()))
                    {
                        *row = old.inner()[index].clone();
                    }
                }
            }
        }
        self.messages[index].1.0 = (header_hash, entries, issue);
        self.refresh_chat_composer(ctx);
    }

    pub fn input(
        ctx: &Context, theme: &Theme, id: Uuid, get: &chk::Get, value: Option<&chk::Value>,
        collect: bool, receive: Option<Rc<ReceiveValue>>,
    ) -> Box<dyn Drawable> {
        let mut solutions = match get {
            chk::Get::String {solutions, ..} | chk::Get::Select {solutions, ..} => {
                solutions.iter().map(|action| ActionData {
                    label: ActivityView::button_label(action.label()),
                    active: ActivityView::action_active(action),
                    icon: ActivityView::action_icon(action),
                    on_click: ActivityView::callback(action.clone(), Some(id)),
                }).collect::<Vec<_>>()
            }
            chk::Get::Photo {..} => {
                let label = if matches!(value, Some(chk::Value::Data(Some(chk::Data::Image(_))))) {
                    "Change Photo"
                } else {"Choose Photo"};
                vec![ActionData {
                    label: label.into(), active: None, icon: Icons::Photos,
                    on_click: ActivityView::callback(chk::Action::PickImage, Some(id)),
                }]
            }
            chk::Get::Choice {..} | chk::Get::Avatar {..} | chk::Get::ScanQr {..} => vec![],
        };
        let mut children: Vec<Box<dyn Drawable>> = vec![];
        if matches!(get, chk::Get::Photo {..})
            && !matches!(value, Some(chk::Value::Data(Some(chk::Data::Image(_)))))
        {
            children.push(Box::new(pelican_ui::components::Icon::new(theme, Icons::Photos, None, 48.0)));
        }
        children.push(match get {
            chk::Get::String {label, ..} => {
                let value = match value {Some(chk::Value::String(value)) => Some(value.as_str()), _ => None};
                let placeholder = (!label.trim().is_empty()).then(|| format!("Enter {}...", label.to_lowercase()));
                Box::new(Bin(Stack::new(
                    Offset::Start, Offset::Start, Size::Fit,
                    Size::custom(|heights| (heights[0].1, heights[0].1)), Padding::default(),
                ), TextInput::new(
                    theme, id, value, (!collect).then_some(label.as_str()), placeholder.as_deref(), None, None,
                )))
            }
            chk::Get::Choice {options, ..} => {
                let index = match value {Some(chk::Value::Choice(index)) => *index, _ => 0};
                Box::new(RadioSelector::new(theme, index, options.iter().map(|(label, description)| (
                    label.as_str(), description.as_str(),
                    Box::new(|_: &mut Context, _: &Theme| {}) as Box<dyn pelican_ui::Callback>,
                )).collect()))
            }
            chk::Get::Select {label, items, count, ..} => {
                let app = ctx.resource::<chk::Context>().unwrap();
                let selected = match value {
                    Some(chk::Value::Select(values)) => values.iter().map(chk::Id::to_string).collect(), _ => vec![],
                };
                let limit = match count.1 {
                    Bound::Included(limit) => limit, Bound::Excluded(limit) => limit.saturating_sub(1),
                    Bound::Unbounded => usize::MAX,
                };
                Box::new(SelectionInput::with_actions(theme, Selector::from_parts(
                    id, label.clone(), items.iter().map(|item| (
                        ActivityView::selector_item(&app, theme, item), item.id.to_string(),
                    )).collect(), selected, limit, false, false,
                ), std::mem::take(&mut solutions)))
            }
            chk::Get::Avatar {label, fallback, presets, solutions} => {
                let content = match value {
                    Some(chk::Value::Data(Some(chk::Data::Image(image)))) => AvatarContent::Image(image.clone()),
                    _ => AvatarContent::icon(ActivityView::icon(fallback), AvatarIconStyle::Secondary),
                };
                let prefix = presets.as_deref().map(|folder| format!("{}/", folder.trim_end_matches('/')));
                let action: Option<Box<dyn pelican_ui::Callback>> =
                    if let Some(prefix) = prefix.filter(|prefix| {
                        theme.brand().images.keys().any(|name| name.starts_with(prefix))
                    }) {
                        drop(ActivityView::avatar_presets(ctx, theme, &prefix));
                        let title = if label.is_empty() || label == "Avatar" {"Profile photo".into()}
                            else {label.clone()};
                        let solutions = solutions.clone();
                        Some(Box::new(move |ctx: &mut Context, theme: &Theme| {
                            ActivityView::avatar_picker(ctx, theme, id, &title, &prefix, &solutions);
                        }))
                    } else {
                        solutions.first().cloned().map(|action| ActivityView::callback(action, Some(id)))
                    };
                Box::new(AvatarInput::new(
                    theme, id, content, Some((Icons::Edit, AvatarIconStyle::Secondary)), action,
                ))
            }
            chk::Get::Photo {..} => match value {
                Some(chk::Value::Data(Some(chk::Data::Image(image)))) => {
                    let width = (ctx.window.area().size.0 - 48.0).min(360.0).max(160.0);
                    let height = width * image.dimensions.1 as f32 / image.dimensions.0 as f32;
                    Box::new(Bin(Stack::new(
                        Offset::Center, Offset::Center, Size::Static(width), Size::Static(height), Padding::default(),
                    ), Some(image.clone())))
                }
                _ => Box::new(Bin(Stack::default(), None::<chk::Image>)),
            },
            chk::Get::ScanQr {..} => {
                let preset = match value {Some(chk::Value::String(value)) => Some(value.clone()), _ => None};
                let on_find: Box<dyn QrCodeFound> = match receive {
                    Some(receive) => Box::new(move |ctx: &mut Context, value: String| {
                        let receive = receive.clone();
                        ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                            receive(ctx, Ok(chk::Value::String(value.clone())));
                        }));
                    }),
                    None => Box::new(move |ctx: &mut Context, _: String| {
                        ctx.emit(TextInputEvent::Submit {id});
                    }),
                };
                Box::new(QRCodeScanner::new(theme, preset, on_find))
            }
        });
        if !solutions.is_empty() {
            let offset = if matches!(get, chk::Get::Photo {..}) {Offset::Center} else {Offset::Start};
            children.push(Box::new(QuickActions::new(theme, offset, solutions)));
        }
        if matches!(get, chk::Get::ScanQr {..}) {
            children.push(Box::new(Bin(Stack::default(), None::<Alert>)));
        }
        let layout = if matches!(get, chk::Get::Avatar {..} | chk::Get::Photo {..} | chk::Get::ScanQr {..}) {
            Column::center(16.0)
        } else {
            Column::start(16.0)
        };
        Box::new(Bin(layout, children))
    }

    pub fn selector_item(app: &chk::Context, theme: &Theme, item: &chk::ListItem) -> SelectorItem {
        SelectorItem {
            title: item.title.clone(), subtitle: item.subtitle.clone().unwrap_or_default(),
            avatar: item.visual.as_ref().map(|visual| ActivityView::visual_avatar(app, visual)),
            secondary: item.secondary.clone(), badge: item.badge,
            flair: item.flair.as_ref().map(|(icon, tone)| {
                (ActivityView::icon(icon), ActivityView::tone_color(theme, *tone))
            }),
        }
    }

    pub fn value(view: &mut dyn Drawable, get: &chk::Get) -> chk::Value {
        let children = &mut view.downcast_mut::<Bin<Column, Vec<Box<dyn Drawable>>>>().unwrap().1;
        match get {
            chk::Get::String {..} => chk::Value::String(children.iter_mut().find_map(|child| {
                child.downcast_mut::<Bin<Stack, TextInput>>()
            }).unwrap().1.value()),
            chk::Get::Choice {..} => chk::Value::Choice(children.iter_mut().find_map(|child| {
                child.downcast_mut::<RadioSelector>()
            }).unwrap().value()),
            chk::Get::Select {..} => chk::Value::Select(children.iter_mut().find_map(|child| {
                child.downcast_mut::<SelectionInput>()
            }).unwrap().results().into_iter().map(|key| key.parse().unwrap()).collect()),
            chk::Get::Avatar {..} => chk::Value::Data(match children.iter_mut().find_map(|child| {
                child.downcast_mut::<AvatarInput>()
            }).unwrap().content() {
                AvatarContent::Image(image) => Some(chk::Data::Image(image.clone())), AvatarContent::Icon(..) => None,
            }),
            chk::Get::Photo {..} => chk::Value::Data(children.iter_mut().find_map(|child| {
                child.downcast_mut::<Bin<Stack, Option<chk::Image>>>()
            }).unwrap().1.clone().map(chk::Data::Image)),
            chk::Get::ScanQr {..} => chk::Value::String(children.iter_mut().find_map(|child| {
                child.downcast_mut::<QRCodeScanner>()
            }).unwrap().found().unwrap_or_default()),
        }
    }

    pub fn input_error(
        theme: &Theme, view: &mut dyn Drawable, get: &chk::Get, error: Option<String>,
    ) {
        let children = &mut view.downcast_mut::<Bin<Column, Vec<Box<dyn Drawable>>>>().unwrap().1;
        match get {
            chk::Get::String {..} => children.iter_mut().find_map(|child| {
                child.downcast_mut::<Bin<Stack, TextInput>>()
            }).unwrap().1.error(error.map_or(Ok(()), Err)),

            chk::Get::ScanQr {..} => {
                children.last_mut().unwrap().downcast_mut::<Bin<Stack, Option<Alert>>>().unwrap().1 =
                    error.map(|error| Alert::danger(theme, &error, None));
            }
            chk::Get::Choice {..} | chk::Get::Avatar {..} | chk::Get::Photo {..} | chk::Get::Select {..} => {}
        }
    }
    pub fn callback(action: chk::Action, target: Option<Uuid>) -> Box<dyn pelican_ui::Callback> {
        ActivityView::action_callback(action, target, false)
    }
    pub fn action_callback(
        action: chk::Action, target: Option<Uuid>, replace: bool,
    ) -> Box<dyn pelican_ui::Callback> {
        if matches!(action, chk::Action::PickImage) && let Some(id) = target {
            return Box::new(move |ctx: &mut Context, _: &Theme| {
                ctx.emit(ptsd::avatar::AvatarEvent::Upload(id));
            });
        }
        if matches!(action, chk::Action::Paste | chk::Action::TakePhoto
            | chk::Action::PickImage | chk::Action::PickVideo | chk::Action::PickGif)
        {
            return ActivityView::solution(action, Rc::new(move |ctx, value| {
                ActivityView::receive(ctx, target, value);
            }));
        }
        Box::new(move |ctx: &mut Context, theme: &Theme| match &action {
            chk::Action::Done => ctx.emit(NavigationEvent::Root(None)),
            chk::Action::Cancel => ctx.emit(NavigationEvent::Pop),
            _ => {
                let app = ctx.resource::<chk::Context>().unwrap();
                let result = action.execute(&app);
                let air = app.air();
                if ctx.air.me() != air.me() {
                    ctx.air = air;
                    ctx.emit(NavigationChanged);
                }
                match result {
                    Ok(chk::Outcome::Pending(pending)) => {
                        let completed_theme = theme.clone();
                        let label = action.label().to_string();
                        ActivityView::pending(ctx, theme, action.label(), pending, move |ctx, outcome| {
                            ActivityView::action_callback(chk::Action::run(label.clone(), move |_| {
                                Ok(outcome.clone())
                            }), target, replace)(ctx, &completed_theme);
                        });
                    }
                    Ok(chk::Outcome::Push(activity)) => ActivityView::show(ctx, theme, activity, None),
                    Ok(chk::Outcome::Confirmation {title, message, avatar}) => {
                        let next = ActivityView::confirmation(ctx, theme, title, message, avatar);
                        ctx.emit(NavigationEvent::restart(Flow::new(vec![Box::new(next)], None)));
                    }
                    Ok(chk::Outcome::Open(activity)) if replace => {
                        let flow = ActivityView::flow(ctx, theme, activity, false, None);
                        ctx.emit(NavigationEvent::restart(flow));
                    }
                    Ok(chk::Outcome::Open(activity)) => ActivityView::show(
                        ctx, theme, activity, target.map(|id| Rc::new(move |ctx: &mut Context, value| {
                            ActivityView::receive(ctx, Some(id), value);
                        }) as Rc<ReceiveValue>),
                    ),
                    Ok(chk::Outcome::Back(count)) => {
                        for _ in 0..count {ctx.emit(NavigationEvent::Reset);}
                    }
                    Ok(chk::Outcome::Select(item)) => ActivityView::receive(ctx, target, Err(item)),
                    Ok(chk::Outcome::None) => {}
                    Err(message) => {
                        let header = Header::stack(theme, action.label(), None);
                        let (loading_theme, loading_header) = (theme.clone(), header.clone());
                        let view = ActivityView::deferred(theme, header, None, async move {
                            Rc::new(move |_: &mut Context| ActivityView {
                                page: Page::new(loading_header.clone(), Content::new(
                                    Offset::Start, vec![Box::new(Alert::danger(&loading_theme, &message, None))],
                                    Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true),
                                ), None),
                                activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
                                theme: loading_theme.clone(), fields: vec![], messages: vec![],
                                root: false, root_source: None, utility_badge: Watch::shared(false),
                                image: None, video: None, picking_photo: None, receive: None, attachment: Rc::new(RefCell::new(None)),
                                completed: Rc::default(),
                                loading: None, rendered: Cell::new(true), hidden_composer: None, composer_error: None,
                            }) as Rc<PageLoader>
                        });
                        ActivityView::show_native(ctx, view);
                    }
                }
            }
        })
    }

    pub fn action_icon(action: &chk::Action) -> Icons {
        match action {
            chk::Action::Open {icon, ..} => ActivityView::icon(icon),
            chk::Action::Run {..} | chk::Action::Done => Icons::Check,
            chk::Action::Copy(_) => Icons::Copy,
            chk::Action::Share(_) => Icons::Send,
            chk::Action::Paste => Icons::Paste,
            chk::Action::TakePhoto => Icons::Camera,
            chk::Action::PickImage => Icons::Photos,
            chk::Action::PickVideo => Icons::Play,
            chk::Action::PickGif => Icons::Gif,
            chk::Action::Cancel => Icons::Cancel,
        }
    }

    pub fn action_active(action: &chk::Action) -> Option<String> {
        match action {
            chk::Action::Copy(_) => Some("Copied".into()),
            chk::Action::Paste => Some("Pasted Clipboard".into()),
            _ => None,
        }
    }

    pub fn solution(action: chk::Action, receive: Rc<ReceiveValue>) -> Box<dyn pelican_ui::Callback> {
        Box::new(move |ctx: &mut Context, theme: &Theme| {
            let title = action.label();
            match &action {
                chk::Action::Open {activity, ..} => {
                    ActivityView::show(ctx, theme, *activity.clone(), Some(receive.clone()));
                }
                chk::Action::Paste => {
                    let value = match ctx.hardware.get_clipboard() {
                        Some(prism::hardware::Data::Text(text)) => chk::Value::String(text),
                        Some(prism::hardware::Data::Image(image)) => {
                            chk::Value::Data(Some(chk::Data::Image(image)))
                        }
                        Some(prism::hardware::Data::Media(media)) => {
                            chk::Value::Data(Some(chk::Data::Media(media)))
                        }
                        Some(prism::hardware::Data::File(path)) => {
                            chk::Value::Data(Some(chk::Data::File(path)))
                        }
                        None => return,
                    };
                    receive(ctx, Ok(value));
                }
                chk::Action::PickImage | chk::Action::PickVideo | chk::Action::TakePhoto | chk::Action::PickGif => {
                    let header = Header::stack(theme, title, None);
                    let (loading_theme, loading_header) = (theme.clone(), header.clone());
                    let (action, receive) = (action.clone(), receive.clone());
                    let view = ActivityView::deferred(theme, header, None, async move {
                        Rc::new(move |ctx: &mut Context| {
                            let mut children: Vec<Box<dyn Drawable>> = vec![];
                            let (image, video) = match &action {
                                chk::Action::PickImage => (Some(ctx.hardware.pick()), None),
                                chk::Action::PickVideo => (None, Some(ctx.hardware.pick())),
                                chk::Action::TakePhoto => {
                                    let captured = receive.clone();
                                    children.push(Box::new(pelican_ui::components::CameraView::new(
                                        &loading_theme, Box::new(move |ctx: &mut Context, image: chk::Image| {
                                            let captured = captured.clone();
                                            ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                                                captured(ctx, Ok(chk::Value::Data(Some(chk::Data::Image(image.clone())))));
                                            }));
                                        }),
                                    )));
                                    (None, None)
                                }
                                chk::Action::PickGif => {
                                    children.push(Box::new(pelican_ui::interface::system::GifPanel::new(&loading_theme)));
                                    (None, None)
                                }
                                _ => unreachable!(),
                            };
                            let content = Content::new(Offset::Start, children,
                                Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true));
                            let page = if matches!(action, chk::Action::TakePhoto) {
                                Page::edge_to_edge(loading_header.clone(), content, None)
                            } else {Page::new(loading_header.clone(), content, None)};
                            ActivityView {
                                page, activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
                                theme: loading_theme.clone(), fields: vec![], messages: vec![],
                                root: false, root_source: None, utility_badge: Watch::shared(false), image, video, picking_photo: None,
                                receive: (!matches!(action, chk::Action::TakePhoto)).then(|| receive.clone()),
                                attachment: Rc::new(RefCell::new(None)), completed: Rc::default(),
                                loading: None, rendered: Cell::new(true),
                                hidden_composer: None, composer_error: None,
                            }
                        }) as Rc<PageLoader>
                    });
                    ActivityView::show_native(ctx, view);
                }
                _ => ActivityView::callback(action.clone(), None)(ctx, theme),
            }
        })
    }

    pub fn show_native(ctx: &mut Context, view: ActivityView) {
        ctx.emit(NavigationEvent::push(Flow::new(vec![Box::new(view)], None)));
    }

    pub fn confirmation(
        _ctx: &mut Context, theme: &Theme, title: String, message: String,
        avatar: (chk::Visual, String, chk::Tone),
    ) -> ActivityView {
        let header = Header::stack_end(theme, &title);
        let (loading_theme, loading_header) = (theme.clone(), header.clone());
        let loading = pelican_ui::Task::defer(async move {
            Rc::new(move |ctx: &mut Context| {
                let app = ctx.resource::<chk::Context>().unwrap();
                let (visual, icon, tone) = &avatar;
                let visual = Box::new(Avatar::new(
                    &loading_theme, ActivityView::visual_avatar(&app, visual),
                    Some((ActivityView::icon(icon), ActivityView::tone(*tone))),
                    AvatarSize::Xxl, None,
                ));
                ActivityView {
                    page: Page::new(loading_header.clone(), Content::new(
                        Offset::Center, vec![visual, Box::new(Text::default(&loading_theme, &message))],
                        Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true),
                    ), Some(Bumper::stack_end(&loading_theme, None))),
                    activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
                    theme: loading_theme.clone(), fields: vec![], messages: vec![],
                    root: false, root_source: None, utility_badge: Watch::shared(false), image: None,
                    video: None, picking_photo: None, receive: None, attachment: Rc::new(RefCell::new(None)),
                    completed: Rc::default(),
                    loading: None, rendered: Cell::new(true), hidden_composer: None, composer_error: None,
                }
            }) as Rc<PageLoader>
        });
        ActivityView {
            page: Page::new(header, Content::new(Offset::Center, vec![],
                Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| false)), None),
            activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
            theme: theme.clone(), fields: vec![], messages: vec![],
            root: false, root_source: None, utility_badge: Watch::shared(false), image: None,
            video: None, picking_photo: None, receive: None, attachment: Rc::new(RefCell::new(None)),
            completed: Rc::default(),
            loading: Some(loading), rendered: Cell::new(false), hidden_composer: None, composer_error: None,
        }
    }

    pub fn picked(&mut self, ctx: &mut Context, value: Option<chk::Value>) {
        self.image = None;
        self.video = None;
        let receive = self.receive.take().unwrap();
        ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
            if let Some(value) = &value {receive(ctx, Ok(value.clone()));}
        }));
    }

    pub fn receive_gif(&mut self, ctx: &mut Context, event: &dyn prism::events::DynEvent) -> bool {
        if self.activity.is_none() && self.receive.is_some()
            && let Some(ptsd::media::AttachmentEvent(ptsd::media::SendEvent::Gif(gif))) = event.downcast_ref()
        {
            self.picked(ctx, Some(chk::Value::Gif(gif.url.clone())));
            return true;
        }
        false
    }
    pub fn tone(tone: chk::Tone) -> AvatarIconStyle {
        match tone {
            chk::Tone::Default => AvatarIconStyle::Secondary,
            chk::Tone::Brand => AvatarIconStyle::Brand,
            chk::Tone::Success => AvatarIconStyle::Success,
            chk::Tone::Warning => AvatarIconStyle::Warning,
            chk::Tone::Danger => AvatarIconStyle::Danger,
        }
    }

    pub fn tone_color(theme: &Theme, tone: chk::Tone) -> Color {
        let colors = theme.colors();
        match tone {
            chk::Tone::Default => colors.get(ptsd::Text::Secondary),
            chk::Tone::Brand => colors.get(ptsd::Brand),
            chk::Tone::Success => colors.get(ptsd::Status::Success),
            chk::Tone::Warning => colors.get(ptsd::Status::Warning),
            chk::Tone::Danger => colors.get(ptsd::Status::Danger),
        }
    }

    pub fn icon(name: &str) -> Icons {
        [
            Icons::Accounts, Icons::Add, Icons::AddUser, Icons::AppStore, Icons::Baby, Icons::Back,
            Icons::Backspace, Icons::Bitcoin, Icons::Block, Icons::Boot, Icons::Camera, Icons::Cancel,
            Icons::CapslockOn, Icons::Capslock, Icons::Check, Icons::Checkmark, Icons::Close, Icons::Copy,
            Icons::Credential, Icons::Delete, Icons::Discord, Icons::Door, Icons::DownArrow, Icons::Down,
            Icons::Edit, Icons::Emoji, Icons::Error, Icons::Explore, Icons::Facebook, Icons::Forward,
            Icons::Gif, Icons::Group, Icons::Heart, Icons::Home, Icons::Infinite, Icons::Info,
            Icons::Instagram, Icons::Keyboard, Icons::Left, Icons::Link, Icons::Megaphone, Icons::Messages,
            Icons::Microphone, Icons::Monitor, Icons::Notification, Icons::Paste, Icons::PelicanUI, Icons::Photos,
            Icons::Play, Icons::PlayStore, Icons::Profile, Icons::QrCode, Icons::RadioFilled, Icons::Radio,
            Icons::Right, Icons::Scan, Icons::Search, Icons::Send, Icons::Senior, Icons::Settings,
            Icons::Sticker, Icons::Unblock, Icons::Unboot, Icons::Unchecked, Icons::Up, Icons::Wallet,
            Icons::Warning, Icons::X, Icons::Leave, Icons::Capture, Icons::Mute, Icons::Unmute,
            Icons::Report, Icons::Envelope, Icons::ChangeUser,
        ].into_iter().find(|icon| icon.to_string() == name)
            .unwrap_or_else(|| panic!("unknown icon: {name}"))
    }

    pub fn avatar_presets(ctx: &Context, theme: &Theme, prefix: &str) -> pelican_ui::Task<Vec<(String, AvatarContent)>> {
        ctx.resource_or_default::<AvatarPresets>().borrow_mut().entry(prefix.to_owned())
            .or_insert_with(|| {
                let images: Vec<_> = theme.brand().images.iter().filter_map(|(name, image)| {
                    name.strip_prefix(prefix).map(|label| (label.to_owned(), image.clone()))
                }).collect();
                pelican_ui::Task::spawn(move || {
                    let mut images = images;
                    images.sort_by(|a, b| a.0.cmp(&b.0));
                    images.into_iter().map(|(label, image)| {
                        let label = label.split(|c: char| matches!(c, '-' | '_' | '.') || c.is_whitespace())
                            .filter(|word| !word.is_empty()).map(|word| {
                                let mut chars = word.chars();
                                chars.next().unwrap().to_uppercase().chain(chars).collect::<String>()
                            }).collect::<Vec<_>>().join(" ");
                        (label, AvatarContent::image(image))
                    }).collect()
                })
            }).clone()
    }

    pub fn avatar_picker(
        ctx: &mut Context, theme: &Theme, id: Uuid, title: &str, prefix: &str, solutions: &[chk::Action],
    ) {
        let header = Header::stack(theme, title, None);
        let (loading_theme, loading_header) = (theme.clone(), header.clone());
        let images = ActivityView::avatar_presets(ctx, theme, prefix);
        let secondary = solutions.iter().any(|action| matches!(action, chk::Action::TakePhoto)).then(|| (
            ActivityView::button_label("Capture"),
            Box::new(move |ctx: &mut Context, theme: &Theme| {
                let theme = theme.clone();
                ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                    ActivityView::callback(chk::Action::TakePhoto, Some(id))(ctx, &theme);
                }));
            }) as Box<dyn pelican_ui::Callback>,
        ));
        let bumper = Bumper::stack(
            theme, Some(&ActivityView::button_label("Upload")),
            move |ctx: &mut Context, _: &Theme| {
                ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                    ctx.emit(ptsd::avatar::AvatarEvent::Upload(id));
                }));
            }, secondary, false,
        );
        let loading_bumper = bumper.clone();
        let view = ActivityView::deferred(theme, header, Some(bumper), async move {
            let images = images.await.unwrap();
            Rc::new(move |_: &mut Context| {
                let list = ContentChildren::recycled(images.iter().cloned().map(|(label, content)| {
                    let theme = loading_theme.clone();
                    Box::new(move |_: &mut Context, _: Range<usize>| {
                        let selected = content.clone();
                        vec![Box::new(ListItem::new(
                            &theme, Some(Avatar::new(&theme, content.clone(), None, AvatarSize::Md, None)),
                            ListItemInfoLeft::new(&label, None, None, None), None, None, Some(Icons::Forward),
                            move |ctx: &mut Context, _: &Theme| {
                                let selected = selected.clone();
                                ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                                    ctx.emit(ptsd::avatar::AvatarEvent::Set(id, selected.clone()));
                                }));
                            },
                        )) as Box<dyn Drawable>]
                    }) as Box<dyn ContentBuilder>
                }).collect(), Column::start(16.0));
                ActivityView {
                    page: Page::new(loading_header.clone(), Content::new(
                        Offset::Start, vec![Box::new(ListItemSection::new(&loading_theme, None, None, list))],
                        Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true),
                    ), Some(loading_bumper.clone())),
                    activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
                    theme: loading_theme.clone(), fields: vec![], messages: vec![],
                    root: false, root_source: None, utility_badge: Watch::shared(false),
                    image: None, video: None, picking_photo: None, receive: None, attachment: Rc::new(RefCell::new(None)),
                    completed: Rc::default(),
                    loading: None, rendered: Cell::new(true), hidden_composer: None, composer_error: None,
                }
            }) as Rc<PageLoader>
        });
        ActivityView::show_native(ctx, view);
    }

    pub fn receive(ctx: &mut Context, target: Option<Uuid>, value: Result<chk::Value, chk::ListItem>) {
        if let Some(id) = target {
            match value {
                Ok(chk::Value::String(value) | chk::Value::Data(Some(chk::Data::Text(value)))) => {
                    ctx.emit(TextInputEvent::Set {id, value});
                }
                Ok(chk::Value::Data(Some(chk::Data::Image(image)))) => {
                    ctx.emit(ptsd::avatar::AvatarEvent::Set(id, AvatarContent::image(image)));
                }
                Err(item) => {
                    let app = ctx.resource::<chk::Context>().unwrap();
                    let theme = ctx.resource::<Theme>().unwrap();
                    ctx.emit(SelectionEvent(id, SelectionChange::Select(
                        ActivityView::selector_item(&app, &theme, &item), item.id.to_string(),
                    )));
                }
                _ => {}
            }
        } else if let Ok(value) = value {
            let theme = ctx.resource::<Theme>().unwrap();
            let loading_theme = theme.clone();
            let view = ActivityView::deferred(&theme, Header::stack(&theme, "Preview", None), None, async move {
                Rc::new(move |ctx: &mut Context| ActivityView {
                    page: Page::new(Header::stack(&loading_theme, "Preview", None), Content::new(
                        Offset::Start, vec![ActivityView::preview(ctx, &loading_theme, &value)],
                        Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true),
                    ), None),
                    activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
                    theme: loading_theme.clone(), fields: Vec::new(), messages: vec![], root: false, root_source: None,
                    utility_badge: Watch::shared(false), image: None, video: None, picking_photo: None, receive: None,
                    attachment: Rc::new(RefCell::new(None)), completed: Rc::default(),
                    loading: None, rendered: Cell::new(true),
                    hidden_composer: None, composer_error: None,
                }) as Rc<PageLoader>
            });
            ActivityView::show_native(ctx, view);
        }
    }
}

impl fmt::Debug for ActivityView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActivityView").field("page", &self.page).finish_non_exhaustive()
    }
}

impl AppPage for ActivityView {}

impl Drawable for ActivityView {
    fn request_width(&mut self) -> (f32, f32) {self.page.request_width()}
    fn request_height(&mut self, width: f32) -> (f32, f32) {self.page.request_height(width)}
    fn layout(&mut self, size: (f32, f32)) -> LayoutTree {Drawable::layout(&mut self.page, size)}
    fn viewport(&mut self, layout: &LayoutTree, offset: (f32, f32), bound: Rect) {
        Drawable::viewport(&mut self.page, layout, offset, bound);
    }
    fn draw(&self, layout: &LayoutTree, offset: (f32, f32), bound: Rect) -> Vec<Instruction> {
        let instructions = self.page.draw(layout, offset, bound);
        if bound.2 > 0.0 && bound.3 > 0.0 && layout.0.0 > 0.0 && layout.0.1 > 0.0
            && offset.0 < bound.0 + bound.2 && offset.1 < bound.1 + bound.3
            && offset.0 + layout.0.0 > bound.0 && offset.1 + layout.0.1 > bound.1
        {
            self.rendered.set(true);
        }
        instructions
    }
    fn event(&mut self, ctx: &mut Context, layout: &LayoutTree, event: Box<dyn DynEvent>) {
        for event in self.dispatch(ctx, event) {self.page.event(ctx, layout, event);}
    }
    fn retain(&mut self, ctx: &mut Context, old: &dyn Drawable) {
        if let Some(old) = old.downcast_ref::<ActivityView>() {Drawable::retain(&mut self.page, ctx, &old.page);}
    }
    fn changed(&mut self) -> ListenFuture<'_> {
        let mut waits: Vec<ListenFuture<'_>> = Vec::new();
        for (index, (_, (_, source))) in self.messages.iter_mut().enumerate() {
            waits.push(Box::pin(async move {
                let messages = source.changed().await;
                Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                    target.downcast_mut::<ActivityView>().unwrap().refresh_messages(ctx, index, messages);
                }) as ListenCallback
            }));
        }
        if self.rendered.get() && let Some(loading) = self.loading.clone() {
            waits.push(Box::pin(async move {
                let build = loading.await.unwrap();
                Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                    let view = target.downcast_mut::<ActivityView>().unwrap();
                    let mut root_source = view.root_source.take();
                    if let Some((index, roots, refresh)) = &mut root_source {
                        let root = roots(&ctx.resource::<chk::Context>().unwrap())
                            .into_iter().nth(*index).unwrap();
                        *view = ActivityView::build(ctx, &view.theme, root.activity, view.root, view.receive.clone());
                        refresh.value();
                    } else {*view = build(ctx);}
                    view.root_source = root_source;
                }) as ListenCallback
            }));
        }
        let page = &mut self.page;
        waits.push(Box::pin(async move {
            let callback = page.changed().await;
            Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                callback(&mut target.downcast_mut::<ActivityView>().unwrap().page, ctx);
            }) as ListenCallback
        }));
        if self.loading.is_some() {return Box::pin(ChangeHandler::select(waits));}
        if let Some((_, _, refresh)) = &mut self.root_source {
            waits.push(Box::pin(async move {
                refresh.changed().await;
                Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                    target.downcast_mut::<ActivityView>().unwrap().refresh_root(ctx);
                }) as ListenCallback
            }));
        }
        if let Some(sources) = &mut self.refresh {
            for (catalog, snapshot, known) in sources {
                for (instance, _) in known.values_mut() {
                    waits.push(Box::pin(async move {
                        instance.next_snapshot().await;
                        Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                            let view = target.downcast_mut::<ActivityView>().unwrap();
                            view.refresh_live(ctx);
                            if view.root {ctx.emit(NavigationChanged);}
                        }) as ListenCallback
                    }));
                }
                waits.push(Box::pin(async move {
                    let instance = catalog.next().await;
                    let relevant = snapshot.as_ref().is_none_or(|snapshot| {
                        snapshot(instance.as_ref()).is_some()
                    });
                    Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                        if !relevant {return;}
                        let view = target.downcast_mut::<ActivityView>().unwrap();
                        view.refresh_live(ctx);
                        if view.root {ctx.emit(NavigationChanged);}
                    }) as ListenCallback
                }));
            }
        }
        if let Some(image) = &mut self.image {
            waits.push(Box::pin(async move {
                let value = image.next().await.ok().map(|image| chk::Value::Data(Some(chk::Data::Image(image))));
                Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                    target.downcast_mut::<ActivityView>().unwrap().picked(ctx, value);
                }) as ListenCallback
            }));
        }
        if let Some(video) = &mut self.video {
            waits.push(Box::pin(async move {
                let value = video.next().await.ok().map(|media| chk::Value::Data(Some(chk::Data::Media(media))));
                Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                    target.downcast_mut::<ActivityView>().unwrap().picked(ctx, value);
                }) as ListenCallback
            }));
        }
        if let Some((id, picked)) = &mut self.picking_photo {
            let id = *id;
            waits.push(Box::pin(async move {
                let image = picked.next().await.ok();
                Box::new(move |target: &mut dyn Any, ctx: &mut Context| {
                    let view = target.downcast_mut::<ActivityView>().unwrap();
                    view.picking_photo = None;
                    if let Some(image) = image {view.set_photo(ctx, id, image);}
                }) as ListenCallback
            }));
        }
        Box::pin(ChangeHandler::select(waits))
    }
}

impl ActivityView {
    fn pending(
        ctx: &mut Context, theme: &Theme, title: &str, pending: chk::PendingOutcome,
        complete: impl Fn(&mut Context, chk::Outcome) + Clone + 'static,
    ) {
        let owner = ctx.resource::<chk::Context>().unwrap().air().me();
        let header = Header::stack(theme, title, None);
        let (loading_theme, loading_header) = (theme.clone(), header.clone());
        let view = ActivityView::deferred(theme, header, None, async move {
            let mut result = pending.await;
            while let Ok(chk::Outcome::Pending(pending)) = result {result = pending.await;}
            Rc::new(move |ctx: &mut Context| {
                let error = match &result {
                    Ok(outcome) => {
                        let (complete, outcome) = (complete.clone(), outcome.clone());
                        if ctx.resource::<chk::Context>().unwrap().air().me() == owner {
                            ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                                if ctx.resource::<chk::Context>().unwrap().air().me() == owner {
                                    complete(ctx, outcome.clone());
                                }
                            }));
                        }
                        None
                    }
                    Err(message) => Some(message.clone()),
                };
                ActivityView {
                    page: Page::new(loading_header.clone(), Content::new(
                        Offset::Start, error.map(|message| {
                            Box::new(Alert::danger(&loading_theme, &message, None)) as Box<dyn Drawable>
                        }).into_iter().collect(),
                        Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true),
                    ), None),
                    activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
                    theme: loading_theme.clone(), fields: vec![], messages: vec![],
                    root: false, root_source: None, utility_badge: Watch::shared(false),
                    image: None, video: None, picking_photo: None, receive: None, attachment: Rc::new(RefCell::new(None)),
                    completed: Rc::default(),
                    loading: None, rendered: Cell::new(true), hidden_composer: None, composer_error: None,
                }
            }) as Rc<PageLoader>
        });
        ActivityView::show_native(ctx, view);
    }

    fn set_photo(&mut self, ctx: &mut Context, id: Uuid, image: chk::Image) {
        let Some(activity) = self.activity.clone() else {return;};
        let items = self.items.borrow();
        for (get, (position, field)) in ActivityView::questions(&activity, &items).iter().zip(&self.fields) {
            if *field == id && matches!(get, chk::Get::Photo {..}) {
                self.page.content.1.children_mut()[*position] = ActivityView::input(
                    ctx, &self.theme, id, get,
                    Some(&chk::Value::Data(Some(chk::Data::Image(image)))),
                    matches!(activity, chk::Activity::Collect {..}), None,
                );
                self.page.content.refresh(ctx);
                return;
            }
        }
    }

    fn dispatch(&mut self, ctx: &mut Context, event: Box<dyn DynEvent>) -> Vec<Box<dyn DynEvent>> {
        if self.loading.is_some() {return vec![event];}
        if self.receive_gif(ctx, event.as_ref()) {return vec![];}
        if let Some(ptsd::avatar::AvatarEvent::Upload(id)) = event.downcast_ref()
            && let Some(activity) = &self.activity
        {
            let items = self.items.borrow();
            if ActivityView::questions(activity, &items).iter().zip(&self.fields)
                .any(|(get, (_, field))| field == id && matches!(get, chk::Get::Photo {..}))
            {
                self.picking_photo = Some((*id, ctx.hardware.pick()));
                return vec![];
            }
        }
        if event.downcast_ref::<NavigationChanged>().is_some() {
            if self.root_source.is_some() {self.refresh_root(ctx);}
            if self.refresh.is_some() {
                self.refresh_live(ctx);
            } else if self.root_source.is_none() {
                for index in 0..self.messages.len() {
                    let next = self.messages[index].1.1.value();
                    if next != self.messages[index].1.0 {self.refresh_messages(ctx, index, next);}
                }
                if let Some(activity @ chk::Activity::Search {..}) = &self.activity {
                    let query = self.page.content.1.children()[0].downcast_ref::<TextInput>().unwrap().value();
                    let mut results = ActivityView::search_results(ctx, &self.theme, activity, &query);
                    results.retain(ctx, self.page.content.1.children()[1].as_ref());
                    self.page.content.1.children_mut()[1] = results;
                    self.page.content.refresh(ctx);
                }
            }
            self.refresh_chat_composer(ctx);
        }
        if let Some(TextInputEvent::Set {id, value}) = event.downcast_ref()
            && let Some(activity) = &self.activity
        {
            let items = self.items.borrow();
            for (get, (position, field)) in ActivityView::questions(activity, &items).iter().zip(&self.fields) {
                if id == field && matches!(get, chk::Get::ScanQr {..}) {
                    self.page.content.1.children_mut()[*position] = ActivityView::input(
                        ctx, &self.theme, *id, get,
                        (!value.is_empty()).then_some(&chk::Value::String(value.clone())),
                        matches!(activity, chk::Activity::Collect {..}), None,
                    );
                    self.page.content.refresh(ctx);
                    return vec![];
                }
            }
        }
        if let Some(TextInputEvent::Submit {id}) = event.downcast_ref() && *id == self.page.content.id() {
            self.submit(ctx);
            return vec![];
        }
        if let Some(activity @ chk::Activity::Search {..}) = &self.activity
            && let Some(TextInputEvent::Changed {id, value} | TextInputEvent::Set {id, value}) = event.downcast_ref()
            && *id == self.page.content.1.children()[0].downcast_ref::<TextInput>().unwrap().id()
        {
            self.page.content.1.children_mut()[1] =
                ActivityView::search_results(ctx, &self.theme, activity, value);
            self.page.content.refresh(ctx);
            self.page.content.children.set_scroll(0.0);
        }
        if let Some(chk::Activity::ViewAndInput {content, ..}) = &self.activity {
            let is_room = content.iter().any(|display| matches!(display, chk::Display::Messages {supplied: None, ..}));
            if is_room {
                let id = self.hidden_composer.as_mut().or(self.page.bumper.as_mut())
                    .unwrap().message_bar().unwrap().field().id();
                match event.downcast_ref::<ptsd::input::MessageBarEvent>() {
                    Some(ptsd::input::MessageBarEvent::Error {id: target, message}) if *target == id => {
                        self.composer_error = Some(message.clone());
                        self.refresh_chat_composer(ctx);
                        return vec![];
                    }
                    Some(ptsd::input::MessageBarEvent::DismissError(target)) if *target == id => {
                        self.composer_error = None;
                        self.refresh_chat_composer(ctx);
                        return vec![];
                    }
                    _ => {}
                }
                if let Some(composer) = &mut self.hidden_composer {
                    if event.downcast_ref::<ptsd::media::AttachmentEvent>().is_some() {
                        composer.message_bar().unwrap().event(ctx, &LayoutTree::default(), event);
                        return vec![];
                    }
                    if event.downcast_ref::<ptsd::input::MessageBarEvent>().is_some() {return vec![];}
                }
                if event.downcast_ref::<ptsd::input::MessageBarEvent>()
                    == Some(&ptsd::input::MessageBarEvent::Capture)
                {
                    let header = Header::stack(&self.theme, "Take photo", None);
                    let (loading_theme, loading_header) = (self.theme.clone(), header.clone());
                    let view = ActivityView::deferred(&self.theme, header, None, async move {
                        Rc::new(move |_: &mut Context| ActivityView {
                            page: Page::edge_to_edge(loading_header.clone(), Content::new(
                                Offset::Start, vec![Box::new(pelican_ui::components::CameraView::new(
                                    &loading_theme, Box::new(move |ctx: &mut Context, image: chk::Image| {
                                        ctx.emit(NavigationEvent::reset_with_fn(move |ctx: &mut Context| {
                                            ctx.emit(ptsd::media::AttachmentEvent(
                                                ptsd::media::SendEvent::Data(chk::Data::Image(image.clone())),
                                            ));
                                        }));
                                    }),
                                ))], Box::new(|_: &mut Context, _: Vec<&mut Box<dyn Drawable>>| true),
                            ), None),
                            activity: None, items: Rc::new(RefCell::new(vec![])), refresh: None,
                            theme: loading_theme.clone(), fields: vec![], messages: vec![],
                            root: false, root_source: None, utility_badge: Watch::shared(false),
                            image: None, video: None, picking_photo: None, receive: None, attachment: Rc::new(RefCell::new(None)),
                            completed: Rc::default(),
                            loading: None, rendered: Cell::new(true), hidden_composer: None, composer_error: None,
                        }) as Rc<PageLoader>
                    });
                    ActivityView::show_native(ctx, view);
                    return vec![];
                }
            } else {
                let field = self.page.bumper.as_mut().unwrap().message_bar().unwrap().field();
                let id = field.id();
                let paste = event.downcast_ref::<ptsd::input::MessageBarEvent>()
                    == Some(&ptsd::input::MessageBarEvent::Paste)
                    || field.has_focus() && event.downcast_ref::<prism::events::KeyboardEvent>().is_some_and(|event| {
                        matches!(&event.key, prism::events::Key::Character(key) if key.eq_ignore_ascii_case("v"))
                            && event.state == prism::events::KeyboardState::Pressed
                            && (event.modifiers.control || event.modifiers.supermeta)
                    });
                if paste {
                    let value = match ctx.hardware.get_clipboard() {
                        Some(prism::hardware::Data::Image(image)) => Some(chk::Data::Image(image)),
                        Some(prism::hardware::Data::Media(media)) => Some(chk::Data::Media(media)),
                        Some(prism::hardware::Data::File(path)) => Some(chk::Data::File(path)),
                        _ => None,
                    };
                    if let Some(value) = value {
                        *self.attachment.borrow_mut() = Some(chk::Value::Data(Some(value)));
                        self.refresh_composer(ctx);
                        return vec![];
                    }
                }
                if let Some(TextInputEvent::Submit {id: target}) = event.downcast_ref() && *target == id {
                    self.submit_composer(ctx);
                    return vec![];
                }
                if let Some(TextInputEvent::Refresh {id: target}) = event.downcast_ref() && *target == id {
                    self.refresh_composer(ctx);
                }
            }
        }
        vec![event]
    }
}
