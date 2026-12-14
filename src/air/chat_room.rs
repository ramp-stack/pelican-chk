use prism::{Context, air::{Instance, Name}};

use crate::{MessageContent, VideoClip};
use crate::profile::{Profile, PublicProfile};
use crate::extensions::*;

pub use chk::messages::{ChatRoom, ChatRoomAction};
pub use chk::messages::GroupDetails;

pub trait ChatRoomRuntime: ::air::Contract {
    fn can_message(&self, ctx: &mut Context) -> bool;
    fn name(&self, ctx: &mut Context) -> String;
    fn add_members(ctx: &mut Context, room: &mut Instance<Self>, recipients: Vec<Name>);
}
impl ChatRoomRuntime for ChatRoom {
    fn can_message(&self, ctx: &mut Context) -> bool {
        self.can_send(&ctx.air)
    }

    fn name(&self, ctx: &mut Context) -> String {
        self.title(ctx.air.me(), |member| Profile::from_name(ctx, member).pending().visible(ctx).username)
    }

    fn add_members(ctx: &mut Context, room: &mut Instance<Self>, recipients: Vec<Name>) {
        let current = room.pending();
        if current.group.is_none() || !current.members.contains(&ctx.air.me()) {return;}
        let mut recipients: Vec<_> = recipients.into_iter()
            .filter(|name| !current.members.contains(name)).collect();
        recipients.sort_unstable();
        recipients.dedup();
        // Video attachments use separate AIR instances; invitees need those too.
        let videos: Vec<_> = current.messages.iter().filter_map(|message| {
            if let MessageContent::Video(video) = &message.body {Some(video.clone())} else {None}
        }).collect();
        drop(current);
        let clips = if videos.is_empty() {Vec::new()} else {
            ctx.air.instances::<VideoClip>().list().into_values().filter(|clip| {
                videos.iter().any(|video| video.clip == clip.pending().id)
            }).collect()
        };
        for recipient in recipients {
            PublicProfile::share(&ctx.air, recipient);
            room.send(ChatRoomAction::AddMember(recipient));
            room.share(recipient);
            for clip in &clips {clip.share(recipient);}
        }
    }


}
