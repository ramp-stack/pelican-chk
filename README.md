# pelican-chk

Pelican UI renders the app definitions provided by CHK. Use CHK through the
`pelican_chk::chk` re-export.

Once `Orange` implements `chk::App`, connect it to the native application entry point:

```rust
use pelican_chk::{
    chk, Application, Drawable, PelicanApplication, NativeContext, Theme,
};

impl PelicanApplication for Orange {
    fn name() -> String {"Orange".into()}

    fn new(ctx: &mut NativeContext) -> impl Drawable {
        Application::new::<Orange>(ctx, Theme::default())
    }
}

pelican_chk::run!(Orange);
```

`Application::new` receives a native Pelican `Theme`, creates the CHK context, and
renders the app's roots. Replace `Theme::default()` with the configured Pelican theme
for the app. There is no additional bridge-specific `App` trait.

The application name comes from `PelicanApplication::name`; `chk::App` only defines
roots and optional terms.

`ActivityView` maps CHK activities, displays, inputs, and actions to native Pelican
components. `Application` presents optional terms before opening the roots when the
active profile has not accepted them.

`Activity::Collect` becomes a flow with one `Get` per page. Continue validates the
current question and advances; on the last page it submits all answers in their
original order. Back returns to the existing input widgets. An empty collection
keeps a single confirmation page, and submission errors stay on the last page.

For a library app with a desktop companion binary, use the existing library name in
the binary's entry point. For example, when the library is named `main`:

```rust
pelican_chk::binary!(main);
```

The bridge declares only `Application` and `ActivityView`. Native widgets, scrolling,
media players, and navigation come from Pelican UI and PTSD. All bridge source is in
`src/lib.rs`.

Message displays receive a room ID and an optional vector of message IDs. `None`
shows all visible messages; `Some(ids)` shows those messages in room order, and an
empty vector shows none. The bridge watches AIR changes and refreshes the message
list while preserving its composer and the other inputs. Native scrolling renders
up to 20 message rows at a time.

`ActivityView::media(progress, playback_mode)` converts an existing
`moderation::filtering::MediaProgress` into the `Watch` accepted by a Pelican message's
`media` field. It passes the source, playable range, and cover/playback state without
giving Pelican UI access to the review. The caller supplies the review and chooses
the native playback mode; this adapter does not start classification.

Other displays render the values supplied by CHK. Existing applications using the
previous bridge API need to adopt this entry point and CHK's current definitions.
