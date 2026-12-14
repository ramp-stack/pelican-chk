use prism::{Context, air::{Id, Instance, Name}, hardware::Data};

use std::{cell::RefCell, collections::{HashMap, HashSet}, rc::Rc};

use crate::messages::ChatRoom;

type ArchiveCache = Rc<RefCell<HashMap<(Name, Id), Option<Rc<ArchivedChat>>>>>;

pub use chk::air::archived_chat::{ArchivedChat, RoomView};

pub trait ArchiveStorage: Sized {
    fn save(self, ctx: &Context);
    fn load(ctx: &Context, room: Id) -> Option<Rc<ArchivedChat>>;
}
impl ArchiveStorage for ArchivedChat {
    fn save(self, ctx: &Context) {
        ctx.hardware.set_cache(
            &ArchivedChat::key(self.owner, self.room),
            &Data::Text(serde_json::to_string(&self).unwrap()),
        ).unwrap();
        ctx.resource_or_default::<ArchiveCache>().borrow_mut()
            .insert((self.owner, self.room), Some(Rc::new(self)));
    }

    fn load(ctx: &Context, room: Id) -> Option<Rc<ArchivedChat>> {
        let owner = ctx.air.me();
        let cache = ctx.resource_or_default::<ArchiveCache>();
        if let Some(snapshot) = cache.borrow().get(&(owner, room)) {return snapshot.clone();}
        let Some(data) = ctx.hardware.get_cache(&ArchivedChat::key(owner, room)) else {
            cache.borrow_mut().insert((owner, room), None);
            return None;
        };
        let snapshot = Rc::new(serde_json::from_str::<ArchivedChat>(
            &String::try_from(data).unwrap(),
        ).unwrap());
        cache.borrow_mut().insert((owner, room), Some(snapshot.clone()));
        Some(snapshot)
    }

}

pub trait NativeRoomView<'a>: Sized {
    fn open(ctx: &Context, room: &'a Instance<ChatRoom>) -> Self;
    fn confirmed_sent(&self, room: &Instance<ChatRoom>, owner: Name) -> HashSet<Id>;
}
impl<'a> NativeRoomView<'a> for RoomView<'a> {
    fn open(ctx: &Context, room: &'a Instance<ChatRoom>) -> Self {
        RoomView::new(ctx.air.me(), room.pending(), || ArchivedChat::load(ctx, room.id()))
    }
    fn confirmed_sent(&self, room: &Instance<ChatRoom>, owner: Name) -> HashSet<Id> {
        self.sent(owner, room.confirmed().as_deref())
    }
}
