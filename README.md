# pelican-chk

Pelican UI's renderer and adapter for CHK applications.

CHK owns page descriptions, application state, validation, navigation decisions,
and asynchronous work. This crate maps CHK's public APIs to native Pelican widgets.
PTSD provides the shared drawing adapter for CHK controllers.

## Use from a sibling application

```toml
[dependencies]
pelican-chk = {path = "../pelican-chk"}
```

```rust
use pelican_chk::chk;

ramp::run!(pelican_chk::Application<MyApp>);

impl chk::App for MyApp {
    type DesignSystem = pelican_chk::PelicanUi;
    // Supply the rest of the App methods and Invitation type.
}
```

There is no `pelican_ui` feature on CHK. Apps select a bridge explicitly.
CHK's complete public API is re-exported as `pelican_chk::chk`, so apps need
only the `pelican-chk` dependency for CHK and its Pelican adapter.
This project currently uses sibling CHK and Pelican UI checkouts.

`src/lib.rs` contains theme and widget mappings and the Prism application entry point.
Native widgets use their own drawing, layout, event, and update implementations.

External bridges implement CHK's public `DesignSystem` trait. Inputs return a
`Control` containing the native widget, a typed value reader, and optional validation
feedback. Pages return a `PageSurface` containing the native page and typed
operations for accessing content, updating the header and footer, enabling actions,
reading composer focus, and retaining widget state. Widget types do not need to
implement CHK traits.

CHK controllers implement `chk::Controller`, never `Drawable` or `Component`.
Camera capture and playback behavior belong to Pelican UI's native components.
