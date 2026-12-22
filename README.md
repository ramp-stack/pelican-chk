# pelican-chk

Pelican UI renders the app definitions provided by CHK. Use CHK through the
`pelican_chk::chk` re-export.

Once `Orange` implements `chk::App` (`name`, optional `appearance`, `roots`, and optional `terms`), connect it to the native application entry point:

```rust
pelican_chk::run!(Orange);
```

`run!` automatically embeds `$CARGO_MANIFEST_DIR/resources` and builds the Pelican `Theme` from `chk::App::appearance()`. To register native resources such as `Invitations` on `NativeContext`, pass an optional setup closure:

```rust
pelican_chk::run!(Orange, |ctx| {
    // ctx.set_resource(...);
});
```

`Application::new` creates the CHK context and renders the app's roots. The initial
account is public when no accounts are saved; existing and linked accounts retain their
own visibility. The `run!` macro adapts `Application` to Prism internally; app code does
not need to import or return `Drawable`.

Apps receiving contact invitations register `Invitations<chk::Name>` with
`ctx.set_resource` before constructing `Application`. The bridge attaches the
invitation handler and processes incoming links through its change listener.

Apps using moderation register `moderation::ModerationConfig` through the same setup
callback. The bridge invokes moderation initialization for all saved accounts at
startup and on account reload, so queued reports resume for inactive profiles too.
Apps without that resource do not initialize report contracts.

`ActivityView` maps CHK activities, displays, inputs, and actions to native Pelican
components. `Application` presents optional terms before opening the roots when the
active profile has not accepted them.

Pages show their navigation controls before building their content, without a loading indicator.
For `Activity::view`, the callback supplies the title and content together during that build.
Hidden roots and later flow steps wait until they are opened. Returning to a loaded
page keeps its existing controls and scroll position. QR generation and avatar
preparation run on background workers; CHK callbacks and widget construction run on
the UI thread after the first page frame. Apps do not need to configure this behavior.
Avatar presets are prepared when their input appears and cached for reuse throughout
the app session.

Scoped CHK views listen to matching instances and keep catalog discovery active.
Unrelated arrivals and unchanged scoped snapshots do not rebuild the page, including
when returning through navigation. Relevant changes rebuild the view with its latest
title and preserve the scroll position. Ordinary unfiltered views keep their existing
collection-wide refresh behavior.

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

Outgoing message groups show `Sent` or `Sending...` beside their timestamp. AIR's
confirmed message IDs are read once per snapshot, and confirmation changes update
the footer through the existing message listener. A status change starts a new
group, so pending messages do not share a `Sent` footer. Received messages have no
send-status label. Selected-message previews hide their footer; message info keeps
the timestamp and status in its Info table.

A view containing only a photo or video uses an edge-to-edge media viewer below
its header. Photos use Pelican UI's zoomable viewport; videos use its playback
controls. The activity can supply its usual header action, such as message info.
With a message selection action, tapping a confirmed, available photo or video
opens Pelican UI's Carousel. It reads the room's current media when opened and
builds only the selected item. Swiping changes the media and its Info action;
Info uses the supplied message selection action. Leaving an item pauses playback.
Returning from Info preserves the current item's zoom or paused position.
Message displays without a selection action remain non-navigating previews.

The composer prepares selected attachments locally on independent workers and retains
their encoded bytes with the draft. Sending uses `Value::Data` with Maverick's native
data types. The bridge supplies the retained encoding through `Activity::submit_media`
so the application's send callback reuses it. There is no separate sending list.
Outgoing media shows a blank grey placeholder until the message and attachment are confirmed, with status
in the usual timestamp footer. Unsent attachments are not created or shared in AIR.

`ActivityView::media(progress, playback_mode)` converts an existing
`moderation::filtering::MediaProgress` into the `Watch` accepted by a Pelican message's
`media` field. It passes the source, playable range, and cover/playback state without
giving Pelican UI access to the review. The caller supplies the review and chooses
the native playback mode; this adapter does not start classification.

Other displays render the values supplied by CHK. Existing applications using the
previous bridge API need to adopt this entry point and CHK's current definitions.
