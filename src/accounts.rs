use crate::extensions::*;
use air::Secret;
use prism::air::Air;
use prism::drawable::Drawable;
use prism::events::{ChangeHandler, ChildEvent, DynEvent, Event, ListenCallback, ListenFuture};
use prism::hardware::{Data, Hardware};
use ptsd::navigation::NavigationEvent;

use std::{cell::RefCell, fmt, marker::PhantomData, rc::Rc};

use crate::air::link::DeviceLink;
use crate::profile::{Profile, PublicProfile};
use crate::{
    Action, App, Bumper, Context, Display, Flow, FormComplete, FormItem, FormValues,
    ListItem, ListWatch, Watch, Offset, Page, Theme,
};

pub use chk::link::ProfileVisibility;

#[derive(Clone, Debug)]
pub enum AccountEvent {Switch(usize), Create(ProfileVisibility), Import(DeviceLink)}
impl Event for AccountEvent {
    fn pass(&self, _: &mut Context, children: &mut [ChildEvent<'_, Self>]) {
        for child in children {*child.event = Some(self.clone());}
    }
}

pub use chk::account::Accounts;
use chk::account::{Account, AccountState};

pub trait AccountUi: Sized {
    fn badge(&self, ctx: &Context, badge: fn(&Air, &Hardware) -> Watch<bool>) -> Watch<bool>;
    fn picker(&self, ctx: &Context, badge: fn(&Air, &Hardware) -> Watch<bool>) -> Page;
    fn picker_action(&self, badge: fn(&Air, &Hardware) -> Watch<bool>) -> Action;
    fn link_action(&self) -> Action;
    fn create_page() -> Page;
    fn load(ctx: &Context, app: String) -> Accounts;
    fn import(&self, ctx: &Context, link: &DeviceLink);
}
impl AccountUi for Accounts {
    fn badge(&self, ctx: &Context, badge: fn(&Air, &Hardware) -> Watch<bool>) -> Watch<bool> {
        let state = self.0.borrow();
        let badges = state.profiles.iter().enumerate().filter(|(index, _)| *index != state.selected)
            .map(|(_, profile)| RefCell::new(badge(&profile.air, &ctx.hardware)))
            .collect::<Vec<_>>();
        if badges.is_empty() {return false.into();}
        Watch::new(badges, async |badges| {
            let mut waits = badges.iter_mut().map(|badge| Box::pin(badge.get_mut().changed()))
                .collect::<Vec<_>>();
            ChangeHandler::wait(&mut waits).await;
        }, |badges| {
            let mut visible = false;
            for badge in badges {visible |= badge.borrow_mut().value();}
            visible
        })
    }

    fn picker(&self, ctx: &Context, badge: fn(&Air, &Hardware) -> Watch<bool>) -> Page {
        let accounts = self.clone();
        let watchers = self.0.borrow().profiles.iter().map(|profile| (
            (ListWatch::new(profile.air.instances::<Profile>()),
             ListWatch::new(profile.air.instances::<PublicProfile>())),
            badge(&profile.air, &ctx.hardware),
        )).collect::<Vec<_>>();
        Page::watching(watchers, move |_: &mut Context, _: &Theme, updates: Vec<(_, bool)>| {
            let state = accounts.0.borrow();
            let items = state.profiles.iter().enumerate().map(|(index, account)| {
                account.item(index, index == state.selected, updates[index].1)
            }).collect();
            let app = state.app.clone();
            drop(state);
            Page::display("Profiles", vec![Display::list(None, items, None)], None,
                Bumper::stack(
                    Some("Create"), Action::flow(Flow::new(vec![Accounts::create_page()])).get(),
                    Some(("Link".into(), Action::deferred_flow(move |_: &mut Context, theme: &Theme| {
                        Flow::new(vec![Page::scan_device_link(app.clone(), theme)])
                    }).get())),
                ), Offset::Start)
        })
    }

    fn picker_action(&self, badge: fn(&Air, &Hardware) -> Watch<bool>) -> Action {
        let accounts = self.clone();
        Action::deferred_flow(move |ctx: &mut Context, _: &Theme| Flow::from(accounts.picker(ctx, badge)))
    }

    fn link_action(&self) -> Action {
        let accounts = self.clone();
        Action::deferred_flow(move |ctx: &mut Context, _: &Theme| {
            let state = accounts.0.borrow();
            let visibility = state.profiles[state.selected].visibility;
            let app = state.app.clone();
            drop(state);
            Flow::from(Page::device_link(DeviceLink::offer(ctx.air.clone(), visibility, app)))
        })
    }

    fn create_page() -> Page {
        let submit = Box::new(move |_: &mut Context, values: &FormValues| {
            let Some(crate::State::Enumerator(index)) = values.get(0) else {
                return FormComplete::Stay;
            };
            let visibility = [ProfileVisibility::Private, ProfileVisibility::Public][*index];
            FormComplete::Action(Action::custom(
                move |ctx: &mut Context, _: &Theme| ctx.emit(AccountEvent::Create(visibility)),
            ))
        });

        Page::form(vec![FormItem::optional("New Profile", crate::Input::enumerator(vec![
            (
                "Private".to_string(),
                "Your profile details stay private. Others can personalize how you appear to them.".to_string(),
            ),
            (
                "Public".to_string(),
                "Anyone can view your profile information. Updates are visible to other people.".to_string(),
            ),
        ]))], Some(submit))
    }

    fn load(ctx: &Context, app: String) -> Accounts {
        chk::account::Accounts(Rc::new(RefCell::new(AccountState::load(
            ctx.air.clone(), app,
            |key| ctx.hardware.get_cache(key).map(|data| String::try_from(data).unwrap()),
        ))))
    }

    fn import(&self, ctx: &Context, link: &DeviceLink) {
        let (secret, visibility) = link.credentials().unwrap();
        self.0.borrow_mut().insert(ctx, secret, visibility);
        link.complete();
    }

}

pub struct AccountHost<A: App> {
    inner: Box<dyn Drawable>,
    accounts: Accounts,
    theme: Theme,
    loading: Option<Air>,
    prepared: Option<Box<dyn Drawable>>,
    app: PhantomData<A>,
}

impl<A: App> AccountHost<A> {
    pub fn new(ctx: &mut Context) -> AccountHost<A> {
        let accounts = Accounts::load(ctx, A::name());
        ctx.air = accounts.active();
        ctx.set_resource(accounts.clone());
        let loading = accounts.loading().then(|| ctx.air.clone());
        let (inner, theme) = if loading.is_some() {
            let theme = A::new(ctx).theme();
            (Page::loading("Profile", "Loading profile...").build(ctx, &theme, true, None, 1) as Box<dyn Drawable>, theme)
        } else {(A::new(ctx).build(ctx), ctx.resource::<Theme>().unwrap())};
        AccountHost {inner, accounts, theme, loading, prepared: None, app: PhantomData}
    }

    pub fn reload(&mut self, ctx: &mut Context) {
        ctx.hardware.keyboard().hide();
        // Events queued by the previous page must not act on the new account.
        drop(ctx.events());
        ctx.air = self.accounts.active();
        self.loading = self.accounts.loading().then(|| ctx.air.clone());
        self.prepared = None;
        self.inner = if self.loading.is_some() {
            Page::loading("Profile", "Loading profile...").build(ctx, &self.theme, true, None, 1)
        } else {A::new(ctx).build(ctx)};
        if self.loading.is_none() {self.theme = ctx.resource::<Theme>().unwrap();}
    }
}

impl<A: App> Clone for AccountHost<A> {
    fn clone(&self) -> Self {
        AccountHost {
            inner: self.inner.clone(), accounts: self.accounts.clone(), theme: self.theme.clone(),
            loading: self.loading.clone(),
            prepared: self.prepared.clone(), app: PhantomData,
        }
    }
}
impl<A: App> fmt::Debug for AccountHost<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {f.debug_struct("AccountHost").finish()}
}
impl<A: App> crate::Controller for AccountHost<A> {
    fn view(&self) -> &dyn Drawable {self.inner.as_ref()}
    fn view_mut(&mut self) -> &mut dyn Drawable {self.inner.as_mut()}
    fn dispatch(&mut self, ctx: &mut Context, event: Box<dyn DynEvent>) -> Vec<Box<dyn DynEvent>> {
        if self.loading.is_some() && (event.is::<NavigationEvent>() || event.is::<AccountEvent>()) {
            return vec![];
        }
        if let Some(change) = event.downcast_ref::<AccountEvent>() {
            match change {
                AccountEvent::Import(link) => {
                    if !link.active(ctx.air.me()) {return vec![];}
                    self.accounts.import(ctx, link);
                }
                AccountEvent::Switch(index) => self.accounts.0.borrow_mut().save(ctx, *index, None),
                AccountEvent::Create(visibility) => self.accounts.0.borrow_mut().create(ctx, *visibility),
            }
            self.reload(ctx);
        } else {return vec![event];}
        vec![]
    }
    fn changed(&mut self) -> ListenFuture<'_, dyn crate::Controller> {
        Box::pin(async move {
            if let Some(air) = &self.loading {
                if self.prepared.is_none() {
                    air.instances::<Profile>();
                    air.instances::<PublicProfile>();
                }
                air.loaded().await;
                return Box::new(|target: &mut dyn crate::Controller, ctx: &mut Context| {
                    let target = target.downcast_mut::<AccountHost<A>>().unwrap();
                    let Some(interface) = target.prepared.take() else {
                        // Building requests the contracts used by this app's features.
                        // Keep the loading page until those requests finish too.
                        target.prepared = Some(A::new(ctx).build(ctx));
                        target.theme = ctx.resource::<Theme>().unwrap();
                        return;
                    };
                    target.inner = interface;
                    target.loading = None;
                }) as ListenCallback<dyn crate::Controller>;
            }
            let callback = self.inner.as_mut().changed().await;
            Box::new(move |target: &mut dyn crate::Controller, ctx: &mut Context| {
                callback(target.downcast_mut::<AccountHost<A>>().unwrap().inner.as_mut().as_any_mut(), ctx);
            }) as ListenCallback<dyn crate::Controller>
        })
    }
}

pub trait AccountItem {
    fn item(&self, index: usize, current: bool, badge: bool) -> ListItem;
}
impl AccountItem for Account {

    fn item(&self, index: usize, current: bool, badge: bool) -> ListItem {
        let (label, avatar) = match self.visibility {
            ProfileVisibility::Public => {
                let profile = PublicProfile::me(&self.air);
                let profile = profile.pending();
                (profile.username.clone(), profile.avatar.clone())
            }
            ProfileVisibility::Private => {
                let profile = Profile::for_air(&self.air, self.air.me());
                let profile = profile.pending();
                (profile.username.clone(), profile.avatar.clone())
            }
        };
        let action = (!current).then(|| {
            Action::flow(Flow::action_target(
                ("Switch profile", &format!("Switch to {label}?")),
                Display::avatar(avatar.clone(), None),
                ("Switch", Action::custom(move |ctx: &mut Context, _: &Theme| {
                    ctx.emit(AccountEvent::Switch(index));
                })), ("Cancel", Action::None), None,
            ))
        });
        ListItem::avatar(avatar, &label, match self.visibility {
            ProfileVisibility::Private => "Private", ProfileVisibility::Public => "Public",
        },
            current.then_some("Current"), action, badge, None)
    }
}

pub trait AccountStorage {
    fn save(&mut self, ctx: &Context, selected: usize, addition: Option<(Secret, ProfileVisibility)>);
    fn create(&mut self, ctx: &Context, visibility: ProfileVisibility);
    fn insert(&mut self, ctx: &Context, secret: Secret, visibility: ProfileVisibility);
}
impl AccountStorage for AccountState {
    fn save(&mut self, ctx: &Context, selected: usize, addition: Option<(Secret, ProfileVisibility)>) {
        self.update(selected, addition,
            |key, value| ctx.hardware.set_cache(key, &Data::Text(value)).unwrap());
    }
    fn create(&mut self, ctx: &Context, visibility: ProfileVisibility) {
        self.create_with(visibility,
            |key, value| ctx.hardware.set_cache(key, &Data::Text(value)).unwrap());
    }
    fn insert(&mut self, ctx: &Context, secret: Secret, visibility: ProfileVisibility) {
        self.insert_with(secret, visibility,
            |key, value| ctx.hardware.set_cache(key, &Data::Text(value)).unwrap());
    }
}
