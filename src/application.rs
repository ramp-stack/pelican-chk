use prism::drawable::Drawable;
use ptsd::invitations::InvitationLinks;
use std::{fmt, rc::Rc};
use crate::*;

pub trait App: Sized + 'static {
    type Invitation: Clone + std::fmt::Debug + 'static;

    fn name() -> String;
    fn new(ctx: &mut Context) -> Self;
    fn roots(&self, ctx: &mut Context, theme: &Theme, invitations: Option<&Invitations<Self::Invitation>>) -> Vec<RootInfo>;
    fn theme(&self) -> Theme {
        Appearance::default().build(Assets::new(Vec::new()))
    }
    fn keyboard(&self, _ctx: &Context, _theme: &Theme) -> Option<Box<dyn Drawable>> {None}
    fn terms(&self) -> Option<Vec<(String, String)>> {None}
    fn moderation() -> Option<ModerationConfig> {None}
    fn media_filter(_ctx: &Context) -> Option<moderation::LocalFilter> {None}

    fn invitations(&self, _ctx: &mut Context) -> Option<Invitations<Self::Invitation>> {None}

    fn build(self, ctx: &mut Context) -> Box<dyn Drawable> {
        let invitations = self.invitations(ctx);
        if let Some(invitations) = &invitations {invitations.attach(&ctx.hardware);}
        let theme = self.theme();
        let terms = self.terms();
        let display_theme = theme.clone();
        Application::interface(ctx, &theme, terms, move |ctx| {
            Moderation::configure::<Self>(ctx);
            ReceivedMedia::configure::<Self>(ctx);
            let keyboard = self.keyboard(ctx, &display_theme);
            let roots = self.roots(ctx, &display_theme, invitations.as_ref());
            let interface = display_theme.interface(ctx, roots, keyboard);
            match invitations.clone() {
                Some(invitations) => Box::new(ptsd::display::Bin::controlled(InvitationLinks::new(interface, invitations))),
                None => interface,
            }
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Appearance {
    Dark(Color),
    Light(Color),
    Auto(Color),
}

impl Appearance {
    pub fn build(self, assets: Assets) -> Theme {
        Theme::new(self, assets)
    }
}

impl Default for Appearance {
    fn default() -> Self {Appearance::Dark(Color::from_hex("#ffdd00", 255))}
}

#[derive(Clone)]
pub struct Application {
    inner: Box<dyn Drawable>,
    resume: Rc<dyn Fn(&mut Context) -> Box<dyn Drawable>>,
    ready: Watch<bool>,
}

impl Application {
    pub fn interface(
        ctx: &mut Context, theme: &Theme, terms: Option<Vec<(String, String)>>,
        resume: impl Fn(&mut Context) -> Box<dyn Drawable> + 'static,
    ) -> Box<dyn Drawable> {
        ctx.set_resource(theme.clone());
        if let Some(terms) = terms {
            let profile = profile::Profile::me(ctx);
            if !TermsOfService::accepted(&profile, ctx.air.me()) {
                let ready = Watch::shared(false);
                let mut accepted = ready.clone();
                let page = TermsOfService::page(ctx, terms,
                    Box::new(move |_: &mut Context| accepted.set(true)));
                let root = RootInfo::icon(ctx, theme, Icons::Info, "Terms", page, false);
                return Box::new(ptsd::display::Bin::controlled(Application {
                    inner: theme.interface(ctx, vec![root], None),
                    resume: Rc::new(resume), ready,
                }));
            }
        }
        resume(ctx)
    }
}

impl fmt::Debug for Application {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Application").field("inner", &self.inner).finish_non_exhaustive()
    }
}

impl crate::Controller for Application {
    fn view(&self) -> &dyn prism::drawable::Drawable {self.inner.as_ref()}
    fn view_mut(&mut self) -> &mut dyn prism::drawable::Drawable {self.inner.as_mut()}
    fn changed(&mut self) -> prism::events::ListenFuture<'_, dyn crate::Controller> {
        let mut waits: Vec<prism::events::ListenFuture<'_, dyn crate::Controller>> = vec![];
        let source = &mut self.ready;
        waits.push(Box::pin(async move {
            source.changed().await;
            Box::new(move |target: &mut dyn crate::Controller, ctx: &mut Context| {
                let target = target.downcast_mut::<Application>().unwrap();
                target.inner = (target.resume)(ctx);
            }) as prism::events::ListenCallback<dyn crate::Controller>
        }));
        let view = self.inner.as_mut();
        waits.push(Box::pin(async move {
            let callback = prism::drawable::Drawable::changed(view).await;
            Box::new(move |target: &mut dyn crate::Controller, ctx: &mut Context| {
                callback(target.view_mut().as_any_mut(), ctx);
            }) as prism::events::ListenCallback<dyn crate::Controller>
        }));
        Box::pin(prism::events::ChangeHandler::select(waits))
    }
}

// Current WIPS:
// AccountHost (Account Switching)
// Video playback
// Camera capture
// App invitations
// Media Filtering