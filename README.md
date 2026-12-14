# pelican-chk

Pelican's presentation and platform integration for CHK. The independent CHK crate is
re-exported as `pelican_chk::chk`.

## Present independent CHK definitions

Build a form with `chk::Step::form`, `chk::FormItem`, and `chk::Input`, then convert it:

```rust
use pelican_chk::chk::{Action, FormComplete, FormItem, Input, Step};

let definition = Step::form(
    "Add contact",
    vec![FormItem::required("AirName", Input::text(""))],
    Action::new("Add", |answers| {
        if let Some(pelican_chk::chk::State::Text(name)) = answers.get(0) {
            println!("Adding {name}");
        }
        FormComplete::Continue
    }),
);
let page = pelican_chk::Page::from(definition);
```

The adapter maps questions to native controls, preserves the title and submit label,
and sends their values through CHK's validation before invoking the action. Independent
flows convert through `pelican_chk::Flow::from`. `PelicanUi::application` presents a
`chk::App` in an existing context and theme.

## Platform applications

`pelican_chk::App` configures the platform integration used by Orange, including roots,
theme, invitations, moderation and media filtering. Use `pelican_chk::Application<A>`
as the Prism application entry point. Platform types are exported at the crate root;
`pelican_chk::chk` always refers to the independent core.

Pelican is selected by depending on this bridge. There is no `DesignSystem` trait or
associated type to configure here. `Appearance` builds the concrete Pelican theme.

`page`, `form`, `items`, `application` and `accounts` own native composition and app lifecycle,
accounts, live AIR integration, and the existing profile/messaging page presets.
`renderer` maps those native presentation choices to Pelican widgets. `definition`
maps independent CHK descriptions into those components.

AIR contract definitions remain in CHK. Public extension traits in `extensions` add
platform operations and page presets to those contracts without duplicating the
contracts or giving CHK a dependency on Prism or PTSD.

Native actions hold presentation callbacks, native flows, or a shared `chk::Action`.
CHK actions have concrete submissions and vectors of steps. `PelicanUi::execute` handles
platform capabilities and calls CHK's shared actions with the existing AIR handle.
Orange uses that same path.

A `chk::Step` becomes one native page. A `Vec<chk::Step>` becomes
an ordered sequence; field positions, validation, and submission decisions remain in
CHK. The core does not use the term page or depend on graphical navigation.

Applications can use `pelican_chk::run!`, `pelican_chk::binary!`, and the re-exported
`include_dir` for startup and bundled resources without direct UI or platform dependencies.

Both app interfaces make terms optional. With no terms, the application opens directly;
with terms, the acceptance screen appears only for a profile that has not accepted them.
