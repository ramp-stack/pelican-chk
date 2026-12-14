use crate::extensions::*;
use prism::{Context, air::{Instance, Name}};
use ptsd::layout::Offset;
use uuid::Uuid;


use crate::closure::{FormSubmit, ValidityFn};
use crate::{AvatarIconStyle, Header, HeaderIcon, Icons, ProfileView, Theme};
use crate::form::{FormItem, FormValues, State};
use crate::items::{Action, ActionItem, Display, Input, Item, ListItem};
use crate::messages::ChatRoom;
use crate::air::profile::{Profile, ProfileAction, PublicProfile};
use crate::{Bumper, ContactInvitations, Flow, FormComplete, ListWatch, Page};

pub use chk::profile::ProfileFeature;

pub trait ProfilePages: Sized {
    fn submit_selection(
        selector_id: Uuid, invitations: &ContactInvitations, theme: &Theme,
        excluded: Vec<Name>, input_id: Uuid,
    ) -> Box<dyn FormSubmit>;
    fn submit_contact(invitations: ContactInvitations, id: Uuid, features: Vec<ProfileFeature>) -> Box<dyn FormSubmit>;
    fn to_view(&self) -> ProfileView;
    fn name(&self) -> String;
    fn profile_view(
        invitations: &ContactInvitations, ctx: &mut Context, profile: Instance<Profile>,
        actions: Option<Vec<Display>>, contact: Option<Vec<Display>>, extra: Vec<Display>,
        features: Vec<ProfileFeature>,
    ) -> Page;
    fn editing(
        is_me: bool, profile: Instance<Profile>, is_mobile: bool, display: Option<Vec<Display>>,
        header: Option<HeaderIcon>,
    ) -> Page;
}
impl ProfilePages for Profile {
    fn submit_selection(
        selector_id: Uuid, invitations: &ContactInvitations, theme: &Theme,
        excluded: Vec<Name>, input_id: Uuid,
    ) -> Box<dyn FormSubmit> {
        let invitations = invitations.clone();
        let theme = theme.clone();
        Box::new(move |ctx: &mut Context, values: &FormValues| {
            let Some(State::Text(value)) = values.get(0) else {return FormComplete::Stay;};
            let name = match invitations.validate_contact(&ctx.air, value, &excluded, true) {
                Ok(name) => name,
                Err(_) => {
                    ctx.emit(crate::TextInputEvent::Changed {
                        id: input_id, value: value.to_string(),
                    });
                    return FormComplete::Stay;
                }
            };
            let profile = Profile::from_name(ctx, name);
            let Some(row) = ListItem::recipient(ctx, &theme, &profile.pending()) else {
                return FormComplete::Continue;
            };
            FormComplete::Reset(crate::Action::select(selector_id, row, name.to_string()))
        })
    }

    fn submit_contact(invitations: ContactInvitations, id: Uuid, features: Vec<ProfileFeature>) -> Box<dyn FormSubmit> {
        Box::new(move |ctx: &mut Context, values: &FormValues| {
            let Some(State::Text(value)) = values.get(0) else {return FormComplete::Stay;};
            let name = match invitations.validate_contact(&ctx.air, value, &[], false) {
                Ok(name) => name,
                Err(_) => {
                    ctx.emit(crate::TextInputEvent::Changed {
                        id, value: value.to_owned(),
                    });
                    return FormComplete::Stay;
                }
            };
            let mut profile = Profile::from_name(ctx, name);
            FormComplete::Replace(Box::new(Page::profile(&invitations, ctx, &mut profile, features.clone())))
        })
    }

    fn to_view(&self) -> ProfileView {
        ProfileView {
            name: self.name, username: self.username.clone(), pfp: self.avatar.clone().into(),
        }
    }

    fn name(&self) -> String {
        let c: Vec<_> = self.name.to_string().chars().collect();
        format!(
            "{}...{}", c[..17].iter().collect::<String>(),
            c[c.len() - 4..].iter().collect::<String>()
        )
    }

    fn profile_view(
        invitations: &ContactInvitations, ctx: &mut Context, profile: Instance<Profile>,
        actions: Option<Vec<Display>>, contact: Option<Vec<Display>>, extra: Vec<Display>,
        features: Vec<ProfileFeature>,
    ) -> Page {
        let visible = profile.pending().visible(ctx);
        let name = visible.name;
        let is_me = name == ctx.air.me();

        let mut display =
            vec![Display::Avatar { content: visible.avatar.clone().into(), flair: None }];

        let report = actions.is_none() && features.contains(&ProfileFeature::Report);
        display.extend(actions.unwrap_or_else(|| {
            let mut actions = Vec::new();
            if features.contains(&ProfileFeature::Message) {
                actions.push(ActionItem::new(
                    Action::present_message(invitations, name, features.clone()), "Message", Icons::Messages,
                ));
            }
            if features.contains(&ProfileFeature::Block) {
                actions.push(ActionItem::block_profile(ctx, &profile));
            }
            if features.contains(&ProfileFeature::Mute)
                && let Some(room) = ChatRoom::find_direct(&ctx.air, name) {
                actions.push(ActionItem::mute(ctx, room));
            }
            if actions.is_empty() {vec![]} else {vec![Display::Actions {actions, as_icons: true}]}
        }));
        if !visible.about.is_empty() {
            display.push(Display::Cta {
                label: "About me".into(), data: None,
                instructions: visible.about.to_string(), actions: vec![],
            });
        }
        display.extend(contact.unwrap_or_else(|| vec![Display::airname(
            name, Page::display_qr_code(
                "Share AirName", &name.to_string(), "Scan to share AirName.", ctx.window.is_mobile,
            ), vec![],
        )]));
        if report && name != ctx.air.me() && let Some(report) = crate::Moderation::report_action(ctx, name) {
            display.push(Display::actions(vec![report], false));
        }
        display.extend(extra);
        let items = display.into_iter().map(Item::Display).collect();
        let header = (is_me || PublicProfile::find(&ctx.air, name).is_none()).then(|| {
            let invitations = invitations.clone();
            HeaderIcon {
                icon: Icons::Edit, badge: false.into(),
                action: Action::deferred_flow(move |ctx: &mut Context, _: &Theme| {
                    let mut profile = profile.clone();
                    let page = if PublicProfile::find(&ctx.air, name).is_some() {
                        Page::profile(&invitations, ctx, &mut profile, features.clone())
                    } else {
                        Profile::editing(is_me, profile, ctx.window.is_mobile, None, None)
                    };
                    Flow::new(vec![page])
                }),
            }
        });
        Page::Content {
            header: Header::stack(&visible.username, header),
            items, bumper: Bumper::None, offset: Offset::Start,
            lifecycle: None, identity: None, reveal_child: None, edge_to_edge: false,
        }
    }

    fn editing(
        is_me: bool, profile: Instance<Profile>, is_mobile: bool, display: Option<Vec<Display>>,
        header: Option<HeaderIcon>,
    ) -> Page {
        let p = (*profile.pending()).clone();
        let mut profile = profile;
        let avatar = FormItem::optional("Avatar", Input::avatar_picker(
            p.avatar.clone(), Some((Icons::Edit, AvatarIconStyle::Secondary)),
        ));
        let username = FormItem::required("Username", Input::text(
            Uuid::new_v4(), "Username", None, true, Some(p.username.clone()), None,
        ));
        let closure = Box::new(move |ctx: &mut Context, objects: &FormValues| {
            let name = profile.pending().name;
            if name != ctx.air.me() && PublicProfile::find(&ctx.air, name).is_some() {
                return FormComplete::Stay;
            }
            if let Some(State::Text(result)) = objects.get(1) && *result != profile.pending().username {
                profile.send(ProfileAction::ChangeUsername(result.to_string()));
            }
            if let Some(State::Text(result)) = objects.get(2) && *result != profile.pending().about {
                profile.send(ProfileAction::ChangeAbout(result.to_string()));
            }
            if let Some(State::Avatar(result)) = objects.get(0) {
                let avatar = result.clone().into();
                if avatar != profile.pending().avatar {profile.send(ProfileAction::ChangeAvatar(avatar));}
            }
            FormComplete::Continue
        }) as Box<dyn FormSubmit>;

        let my_name = p.name;
        let display = display.unwrap_or_else(|| if is_me {
            vec![Display::airname(my_name, Page::display_qr_code(
                "Share AirName", &my_name.to_string(), "Scan to share AirName.", is_mobile,
            ), vec![])]
        } else {
            vec![]
        });

        Page::Edit {
            title: if is_me {"My profile"} else {"Edit profile"}.into(),
            header,
            items: vec![avatar, username, FormItem::optional("About me", Input::text(
                Uuid::new_v4(), "About me", None, true, Some(p.about), None,
            ))],
            display, on_save: closure,
        }
    }
}


pub trait PublicProfilePages: Sized {
    fn to_view(&self) -> ProfileView;
    fn editing(
        profile: Instance<PublicProfile>, display: Vec<Display>,
        username_validation: Option<Box<dyn ValidityFn>>, avatar: Option<(Uuid, Action)>,
        header: Option<HeaderIcon>,
    ) -> Page;
}
impl PublicProfilePages for PublicProfile {
    fn to_view(&self) -> ProfileView {
        ProfileView {name: self.name, username: self.username.clone(), pfp: self.avatar.clone().into()}
    }

    fn editing(
        mut profile: Instance<PublicProfile>, mut display: Vec<Display>,
        username_validation: Option<Box<dyn ValidityFn>>, avatar: Option<(Uuid, Action)>,
        header: Option<HeaderIcon>,
    ) -> Page {
        let initial = profile.pending().clone();
        let (avatar_id, avatar_action) = avatar.unwrap_or_else(|| {
            let id = Uuid::new_v4();
            (id, Action::pick_photo(id))
        });
        let username_validation = username_validation.unwrap_or_else(|| Box::new(
            |_: &mut Context, state: State| {
                let State::Text(username) = state else {return Err(String::new());};
                if username.trim().is_empty() {
                    Err(String::new())
                } else {Ok(String::new())}
            },
        ));
        let avatar = FormItem::optional("Avatar", Input::avatar_with_id(
            avatar_id, initial.avatar, Some((Icons::Edit, AvatarIconStyle::Secondary)),
            Some(avatar_action),
        ));
        let username = FormItem::new("Username", Input::text(
            Uuid::new_v4(), "Username", None, true, Some(initial.username), None,
        ), username_validation);
        let about = FormItem::optional("About me", Input::text(
            Uuid::new_v4(), "About me", None, true, Some(initial.about), None,
        ));
        let save = Box::new(move |ctx: &mut Context, values: &FormValues| {
            if profile.pending().name != ctx.air.me() {
                return FormComplete::Stay;
            }
            if let Some(State::Text(value)) = values.get(1) && value.trim().is_empty() {
                return FormComplete::Stay;
            }
            if let Some(State::Text(username)) = values.get(1) && username.trim() != profile.pending().username {
                profile.send(ProfileAction::ChangeUsername(username.into()));
            }
            if let Some(State::Text(about)) = values.get(2) && *about != profile.pending().about {
                profile.send(ProfileAction::ChangeAbout(about.into()));
            }
            if let Some(State::Avatar(avatar)) = values.get(0) {
                let avatar = avatar.clone().into();
                if avatar != profile.pending().avatar {profile.send(ProfileAction::ChangeAvatar(avatar));}
            }
            FormComplete::Continue
        }) as Box<dyn FormSubmit>;
        display.push(Display::instructions(
            "This profile can be viewed by people it is shared with.",
        ));
        Page::Edit {
            title: "My profile".into(), header,
            items: vec![avatar, username, about],
            display, on_save: save,
        }
    }
}


pub trait ProfileSearch: Sized {
    fn search(invitations: &ContactInvitations, features: Vec<ProfileFeature>) -> Page;
    fn list_items(
        invitations: &ContactInvitations, ctx: &mut Context,
        profiles: Vec<Instance<Profile>>, features: Vec<ProfileFeature>, query: &str,
    ) -> Vec<ListItem>;
}
impl ProfileSearch for Profile {
    fn search(invitations: &ContactInvitations, features: Vec<ProfileFeature>) -> Page {
        let invitations = invitations.clone();
        Page::search("Contacts", (ListWatch::<Profile>::default(), ListWatch::<PublicProfile>::default()),
            move |ctx, _, (profiles, _), query| vec![Display::list(None,
                Profile::list_items(&invitations, ctx, profiles, features.clone(), query),
                Some(if query.trim().is_empty() {"No contacts yet."} else {"No matching contacts."}),
            )])
    }

    fn list_items(
        invitations: &ContactInvitations, ctx: &mut Context,
        profiles: Vec<Instance<Profile>>, features: Vec<ProfileFeature>, query: &str,
    ) -> Vec<ListItem> {
        let me = ctx.air.me();
        let query = query.to_lowercase();
        let mut entries = profiles.into_iter().filter_map(|instance| {
            let name = instance.pending().name;
            if name == me {return None;}
            let profile = instance.pending().visible(ctx);
            let text = format!("{} {}", profile.username, name).to_lowercase();
            let invitations = invitations.clone();
            let features = features.clone();
            query.split_whitespace().all(|term| text.contains(term)).then(|| (
                name, ListItem::avatar(profile.avatar.clone(), &profile.username,
                    &profile.name(), None, Some(Action::deferred_flow(move |ctx: &mut Context, _: &Theme| {
                        Flow::from(Page::profile(&invitations, ctx, &mut instance.clone(), features.clone()))
                    })), false, None),
            ))
        }).collect::<Vec<_>>();
        entries.sort_by_cached_key(|(name, entry)| (entry.content.title.to_lowercase(), *name));
        entries.into_iter().map(|(_, entry)| entry).collect()
    }
}

