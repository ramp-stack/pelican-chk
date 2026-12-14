use prism::{Context, air::{Air, Id, Instance}};
use prism::hardware::Hardware;

use std::collections::BTreeMap;

use crate::profile::Profile;
use crate::{ListWatch, Watch, Watcher};
pub use crate::{MessageContent, SystemMessage, Sticker, StickerPack, Gif};
pub use crate::{Photo, Video, VideoClip};
pub use super::chat_room::{
    ChatRoom, ChatRoomAction, GroupDetails,
};

pub use super::archived_chat::{ArchivedChat, RoomView};

use crate::extensions::*;
pub use chk::messages::RoomReadState;

pub use chk::messages::Message;

pub trait MessageRuntime: Sized {
    fn current(&self, ctx: &Context, room: &Instance<ChatRoom>) -> Option<Self>;
    fn preview(&self, ctx: &mut Context, group: bool) -> String;

}
impl MessageRuntime for Message {
    fn current(&self, ctx: &Context, room: &Instance<ChatRoom>) -> Option<Self> {
        let data = RoomView::open(ctx, room);
        let me = ctx.air.me();
        if !data.visible(me) {return None;}
        data.messages(me).find(|message| message.id == self.id).cloned()
    }

    fn preview(&self, ctx: &mut Context, group: bool) -> String {
        self.preview_with(ctx.air.me(), group, |name| {
            Profile::from_name(ctx, name).pending().visible(ctx).username
        })
    }


}

pub trait RoomReadRuntime: ::air::Contract {
    fn badge(air: &Air, _: &Hardware) -> Watch<bool>;
    fn open(ctx: &Context, room: Id) -> Instance<Self>;
}
impl RoomReadRuntime for RoomReadState {
    fn badge(air: &Air, _: &Hardware) -> Watch<bool> {
        let me = air.me();
        let air = air.clone();
        Watch::new(
            (ListWatch::new(air.instances::<ChatRoom>()),
             ListWatch::new(air.instances::<RoomReadState>())),
            async |watchers| {watchers.next().await;},
            move |(rooms, reads)| {
                let reads = reads.snapshot().into_iter().filter_map(|instance| {
                    let read = instance.pending();
                    (read.owner == me).then(|| (read.room, read.clone()))
                }).collect::<BTreeMap<_, _>>();
                rooms.snapshot().iter().any(|instance| {
                    let room = instance.pending();
                    RoomReadState::has_unread(&room, me, reads.get(&instance.id()))
                })
            },
        )
    }

    fn open(ctx: &Context, room: Id) -> Instance<Self> {
        RoomReadState::for_room(&ctx.air, room)
    }


}
