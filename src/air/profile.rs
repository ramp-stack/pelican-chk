use prism::{Context, air::{Air, Name, Instance}};

pub use chk::profile::Username;

pub use chk::profile::ContactInvitations;
pub use chk::profile::{Profile, PublicProfile, ProfileAction};

pub trait ProfileRuntime: Sized {
    fn create(ctx: &mut Context, name: Name) -> Instance<Profile>;
    fn me(ctx: &mut Context) -> Instance<Profile>;
    fn from_name(ctx: &mut Context, name: Name) -> Instance<Profile>;
    fn for_air(air: &Air, name: Name) -> Instance<Profile>;
    fn visible(&self, ctx: &mut Context) -> Profile;
}
impl ProfileRuntime for Profile {
    fn create(ctx: &mut Context, name: Name) -> Instance<Profile> {
        Profile::open(&ctx.air, name)
    }
    fn me(ctx: &mut Context) -> Instance<Profile> {
        Profile::open(&ctx.air, ctx.air.me())
    }
    fn from_name(ctx: &mut Context, name: Name) -> Instance<Profile> {
        Profile::open(&ctx.air, name)
    }
    fn for_air(air: &Air, name: Name) -> Instance<Profile> {
        Profile::open(air, name)
    }
    fn visible(&self, ctx: &mut Context) -> Profile {
        self.resolved(&ctx.air)
    }
}

pub trait PublicProfileRuntime: Sized {
    fn find(air: &Air, name: Name) -> Option<Instance<PublicProfile>>;
    fn me(air: &Air) -> Instance<PublicProfile>;
    fn share(air: &Air, recipient: Name);
}
impl PublicProfileRuntime for PublicProfile {
    fn find(air: &Air, name: Name) -> Option<Instance<PublicProfile>> {
        PublicProfile::lookup(air, name)
    }
    fn me(air: &Air) -> Instance<PublicProfile> {
        PublicProfile::own(air)
    }
    fn share(air: &Air, recipient: Name) {
        PublicProfile::share_with(air, recipient);
    }
}
