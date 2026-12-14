use crate::{Context, Watcher};

pub use chk::link::{DeviceLink, ProfileLink, ProfileLinkAction};

impl Watcher for DeviceLink {
    type Output = DeviceLink;
    async fn next(&mut self) -> Option<()> {DeviceLink::next(self).await}
    fn get(&mut self, _: &mut Context) -> DeviceLink {self.clone()}
}
