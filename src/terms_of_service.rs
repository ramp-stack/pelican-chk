use crate::{AccountUi};
use prism::air::{Instance, Name};
use ptsd::utils::Callback;

use crate::Header;
use crate::profile::Profile;
use crate::{Accounts, Action, Bumper, Context, Display, Icons, Item, Offset, Page, Theme};

pub struct TermsOfService;

impl TermsOfService {
    pub fn page(ctx: &Context, terms: Vec<(String, String)>, mut on_accepted: Box<dyn Callback>) -> Page {
        let owner = ctx.air.me();

        let items = chk::TermsOfService::content(terms).into_iter()
            .map(|item| Item::Display(Display::from(item))).collect();

        let accounts = ctx.resource::<Accounts>().filter(|accounts| accounts.can_switch());
        Page::Content {
            header: Header::Home {
                title: "Terms of Service".into(),
                icon: accounts.as_ref().map(|accounts| crate::HeaderIcon {
                    icon: Icons::Accounts, action: accounts.picker_action(|_, _| false.into()),
                    badge: false.into(),
                }),
            },
            items,
            bumper: Bumper::home(Some((
                "Agree and continue".into(), Action::custom(move |ctx: &mut Context, _: &Theme| {
                    if !chk::TermsOfService::accept(&ctx.air, owner) {return;}
                    on_accepted(ctx);
                }).get(),
            )), None),
            offset: Offset::Start,
            lifecycle: None, identity: None, reveal_child: None, edge_to_edge: false,
        }
    }

    pub fn accepted(profile: &Instance<Profile>, owner: Name) -> bool {
        chk::TermsOfService::accepted(&profile.pending(), owner)
    }
}
