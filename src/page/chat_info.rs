use crate::extensions::*;
use prism::{Context, air::{Instance, Name}};
use ptsd::layout::Offset;
use uuid::Uuid;

use crate::blocking::Block;
use std::collections::HashSet;

use crate::{AvatarIconStyle, Header, HeaderIcon, Icons, Theme};
use crate::form::{FormItem, FormValues, State};
use crate::items::{Action, ActionItem, Display, Input, Item, ListItem};
use crate::messages::{ChatRoom, ChatRoomAction, RoomView};
use crate::air::profile::Profile;
use crate::{Bumper, ContactInvitations, Flow, Page, ProfileFeature};

pub trait ChatInfoPages: ::air::Contract {
    fn recipients(values: &FormValues, index: usize) -> Vec<Name>;
    fn submit_message(invitations: ContactInvitations, features: Vec<ProfileFeature>) -> Box<dyn crate::FormSubmit>;
    fn submit_members(room: Instance<ChatRoom>) -> Box<dyn crate::FormSubmit>;
    fn save_group(room: Instance<ChatRoom>) -> Box<dyn crate::FormSubmit>;
    fn info_page(
        invitations: &ContactInvitations, ctx: &mut Context,
        room: Instance<ChatRoom>, features: Vec<ProfileFeature>,
    ) -> Page;
    fn edit_page(room: Instance<ChatRoom>) -> Page;
}
impl ChatInfoPages for ChatRoom {
    fn recipients(values: &FormValues, index: usize) -> Vec<Name> {
        let Some(State::Selection(keys)) = values.get(index) else {return vec![];};
        let mut recipients = Vec::new();
        let mut seen = HashSet::new();
        for key in keys {
            let name = key.parse::<Name>().unwrap();
            if seen.insert(name) {recipients.push(name);}
        }
        recipients
    }

    fn submit_message(invitations: ContactInvitations, features: Vec<ProfileFeature>) -> Box<dyn crate::FormSubmit> {
        Box::new(move |ctx: &mut Context, values: &crate::FormValues| {
            if crate::Moderation::restriction(ctx).is_some() {
                return crate::FormComplete::Stay;
            }
            let recipients = ChatRoom::recipients(values, 0);
            if recipients.is_empty() {return crate::FormComplete::Stay;}
            if recipients.iter().any(|name| Block::am_i_blocked(ctx, *name)) {
                return crate::FormComplete::Stay;
            }
            let room = ChatRoom::create(&ctx.air, recipients);
            crate::FormComplete::Replace(Box::new(Page::messaging(
                ctx, &invitations, room, None, features.clone(),
            )))
        })
    }

    fn submit_members(mut room: Instance<ChatRoom>) -> Box<dyn crate::FormSubmit> {
        Box::new(move |ctx: &mut Context, values: &crate::FormValues| {
            if crate::Moderation::restriction(ctx).is_some() {
                return crate::FormComplete::Stay;
            }
            if !room.pending().members.contains(&ctx.air.me()) {
                return crate::FormComplete::Stay;
            }
            let names = ChatRoom::recipients(values, 0);
            if names.is_empty() {return crate::FormComplete::Stay;}
            if names.iter().any(|name| Block::am_i_blocked(ctx, *name)) {
                return crate::FormComplete::Stay;
            }
            ChatRoom::add_members(ctx, &mut room, names);
            crate::FormComplete::Action(Action::custom(|ctx: &mut Context, _: &Theme| {
                ctx.emit(ptsd::navigation::NavigationEvent::Pop);
            }))
        })
    }

    fn save_group(mut room: Instance<ChatRoom>) -> Box<dyn crate::FormSubmit> {
        Box::new(move |ctx: &mut Context, values: &crate::FormValues| {
            if crate::Moderation::restriction(ctx).is_some() {
                return crate::FormComplete::Stay;
            }
            if !room.pending().members.contains(&ctx.air.me()) {
                return crate::FormComplete::Stay;
            }
            if let Some(crate::State::Avatar(photo)) = values.get(0) {
                let photo = photo.clone().into();
                if photo != room.pending().group.as_ref().unwrap().photo {
                    room.send(ChatRoomAction::SetGroupPhoto(photo));
                }
            }
            if let Some(crate::State::Text(name)) = values.get(1)
                && name.trim() != room.pending().group.as_ref().unwrap().name {
                room.send(ChatRoomAction::RenameGroup(name.trim().to_owned()));
            }
            crate::FormComplete::Continue
        })
    }


    fn info_page(
        invitations: &ContactInvitations, ctx: &mut Context,
        room: Instance<ChatRoom>, features: Vec<ProfileFeature>,
    ) -> Page {
        if let Some(request) = ChatRoom::request_page(ctx, &room) {return request;}
        let view = crate::messages::RoomView::open(ctx, &room);
        if !view.visible(ctx.air.me()) {
            return Page::Content {
                header: Header::stack("Group info", None),
                items: vec![Item::Display(Display::instructions("You left this group."))],
                bumper: Bumper::None, offset: Offset::Start,
                lifecycle: None, identity: None, reveal_child: None, edge_to_edge: false,
            };
        }
        let is_group = view.group.is_some();
        drop(view);
        if is_group {
            let data = RoomView::open(ctx, &room);
            let me = ctx.air.me();
            let active = !matches!(&data, RoomView::Left(_))
                && data.group.is_some() && room.pending().members.contains(&me);
            let items = data.members.iter().map(|name| {
                    let mut profile = Profile::from_name(ctx, *name);
                    let data = profile.pending().visible(ctx);
                    let flow = Flow::new(vec![Page::profile(invitations, ctx, &mut profile, features.clone())]);
                    ListItem::avatar(
                        data.avatar.clone(), &if *name == me {
                            format!("{} (You)", data.username)
                        } else {data.username.clone()}, &data.name(), None,
                        Some(Action::flow(flow)), false, None,
                    )
                }).collect();
            let mut display =
                vec![Display::Avatar { content: crate::AvatarContent::group(data.group.as_ref().unwrap().photo.clone()), flair: None }];
            if active {
                let invitations = invitations.clone();
                let add_room = room.clone();

                display.push(Display::DataList {
                    label: "Group members".into(),
                    instructions: Some(format!("This group has {} members.", data.members.len())),
                    items,
                    actions: Some(vec![
                        ActionItem::new(
                            Action::custom(move |ctx: &mut Context, theme: &Theme| {
                                Flow::add_members(
                                    &invitations, ctx, theme, add_room.clone(),
                                ).show(ctx, theme);
                            }),
                            "Add Members", Icons::Add,
                        ),
                        ActionItem::mute(ctx, room.clone()),
                        ActionItem::leave_group(room.clone()),
                    ]),
                });
            } else {
                display.push(Display::instructions("You are no longer a member of this group."));
                display.push(Display::DataList {
                    label: "Members".into(), instructions: None, items, actions: None,
                });
            }
            drop(data);
            let items = display.into_iter().map(Item::Display).collect();
            let header = active.then(|| HeaderIcon {
                icon: Icons::Edit, badge: false.into(),
                action: Action::deferred_flow(move |_: &mut Context, _: &Theme| {
                    Flow::new(vec![ChatRoom::edit_page(room.clone())])
                }),
            });
            return Page::Content {
                header: Header::stack("Group info", header),
                items, bumper: Bumper::None, offset: Offset::Start,
                lifecycle: None, identity: None, reveal_child: None, edge_to_edge: false,
            };
        }
        let me = ctx.air.me();
        let name = room.pending().members.iter().copied().find(|name| *name != me).unwrap_or(me);
        let profile = Profile::from_name(ctx, name);
        if name == me {
            let profile = profile.pending().visible(ctx);
            return Page::Content {
                header: Header::stack("Chat info", None),
                items: vec![
                    Item::Display(Display::avatar(profile.avatar.clone(), None)),
                    Item::Display(Display::label(&format!("{} (You)", profile.username))),
                    Item::Display(Display::actions(vec![ActionItem::mute(ctx, room)], true)),
                ],
                bumper: Bumper::None, offset: Offset::Start,
                lifecycle: None, identity: None, reveal_child: None, edge_to_edge: false,
            };
        }
        Profile::profile_view(invitations, ctx, profile, None, None, vec![], features)
    }

    fn edit_page(room: Instance<ChatRoom>) -> Page {
        let saved = room.pending().group.clone().unwrap();
        Page::Edit {
            title: "Edit group".into(), header: None,
            items: vec![FormItem::optional("Group photo", Input::avatar_picker(
                crate::AvatarContent::group(saved.photo), Some((Icons::Edit, AvatarIconStyle::Secondary)),
            )), FormItem::new("Group name", Input::text(
                Uuid::new_v4(), "Group name", None, true, Some(saved.name), None,
            ), Box::new(|_: &mut Context, state: State| {
                let State::Text(name) = state else {return Err(String::new());};
                    if name.trim().is_empty() {Err(String::new())}
                    else if name.trim().chars().count() > 80 {
                        Err("Use 80 characters or fewer.".into())
                    } else {Ok(String::new())}
                }))], display: vec![], on_save: ChatRoom::save_group(room),
        }
    }

}

