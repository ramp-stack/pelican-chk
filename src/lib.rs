//! Pelican's CHK adapter, using only the public APIs of both crates.
//! Select `pelican_chk::PelicanUi` as `chk::App::DesignSystem`.

pub use chk;
use chk::design_system::*;
use chk::moderation::media::MediaState;
use chk::{DesignSystem, Control, NumberVariant, State};
use prism::drawable::{Drawable, Svg, text::Align};
use ptsd::display::Bin;
use ptsd::TextSize;
use ptsd::layout::{Offset, Padding, Size, Stack};
use ptsd::utils::TitleSubtitle;
use uuid::Uuid;
use ::pelican_ui::{Callback as NativeCallback, theme::Theme as NativeTheme};
use ::pelican_ui::components::{
    self as native, TextInput, RadioSelector, NumericalInput, SelectionInput,
    QRCodeScanner, Keypad, Icon, Alert, AspectRatioImage, DataItem, QRCode,
};
use ::pelican_ui::components::avatar::{Avatar, AvatarSize};
use ::pelican_ui::components::text::{Text, TextStyle as NativeTextStyle};
use ::pelican_ui::components::button::{ActionData, QuickActions, IconButtonGroup};
use ::pelican_ui::components::list_item::{ListItem as NativeListItem, ListItemInfoLeft, ListItemSection};
use ::pelican_ui::interface::general::{
    Page as NativePage, Header as NativeHeader, Bumper as NativeFooter, Interface,
};
use ::pelican_ui::interface::navigation::RootInfo as NativeRoot;

pub type Application<A> = PelicanUi<chk::Application<A>>;

#[derive(Debug, Clone)]
pub struct PelicanUi<T = NativeTheme> {
    inner: T,
}

impl PelicanUi {
    pub fn branded(config: chk::ChkTheme, assets: Assets, icons: Vec<(Icons, Svg)>, wordmark_width: f32) -> Self {
        let (color, dark) = match config {
            chk::ChkTheme::Dark(color) => (color, Some(true)),
            chk::ChkTheme::Light(color) => (color, Some(false)),
            chk::ChkTheme::Auto(color) => (color, None),
        };
        PelicanUi {inner: NativeTheme::branded(&assets.inner, color, dark, icons, wordmark_width)}
    }

    pub fn native_theme(&self) -> &NativeTheme {&self.inner}

    pub fn callback(mut action: Box<dyn Callback>, theme: &Theme) -> Box<dyn NativeCallback> {
        let theme = theme.clone();
        Box::new(move |ctx: &mut Context, _: &NativeTheme| action(ctx, &theme))
    }

    pub fn action(action: chk::ActionItem, theme: &Theme) -> ActionData {
        ActionData {
            label: chk::ActionItem::format_label(&action.1),
            active: action.2.as_deref().map(chk::ActionItem::format_label), icon: action.3,
            on_click: PelicanUi::callback(action.0.get(), theme),
        }
    }

    pub fn profile(profile: ProfileView) -> native::Profile {
        native::Profile {name: profile.name, username: profile.username, pfp: profile.pfp}
    }

    pub fn header(&self, header: Header, theme: &Theme) -> NativeHeader {
        let native = &self.inner;
        let action = |icon: Option<HeaderIcon>| icon.map(|icon| {
            (Some((icon.icon, PelicanUi::callback(icon.action.get(), theme))), icon.badge)
        }).unwrap_or((None, false.into()));
        match header {
            Header::Stack {title, icon} => {
                let (icon, badge) = action(icon);
                NativeHeader::stack_with_badge(native, &title, icon, badge)
            }
            Header::End {title} => NativeHeader::stack_end(native, &title),
            Header::Home {title, icon} => {
                let (icon, badge) = action(icon);
                NativeHeader::home_with_badge(native, &title, icon, badge)
            }
            Header::Leading {title, icon} => {
                let (icon, badge) = action(icon);
                NativeHeader::home_leading_with_badge(native, &title, icon, badge)
            }
            Header::Messaging {title, profiles, avatar, steps, info} => {
                NativeHeader::messaging_with_avatar(
                    native, title, profiles.into_iter().map(PelicanUi::profile).collect(), avatar, steps,
                    info.map(|action| PelicanUi::callback(action, theme)),
                )
            }
        }
    }

    pub fn footer(&self, footer: Bumper, theme: &Theme, disabled: bool) -> Option<NativeFooter> {
        let native = &self.inner;
        let action = |(label, action): (_, Box<dyn Callback>)| {
            (label, PelicanUi::callback(action, theme))
        };
        Some(match footer {
            Bumper::None => return None,
            Bumper::Default | Bumper::Done => NativeFooter::stack_end(native, None),
            Bumper::Custom {label, action: primary, secondary} => NativeFooter::stack(
                native, Some(&chk::ActionItem::format_label(&label)), PelicanUi::callback(primary.get(), theme),
                secondary.map(|(label, secondary)| action((chk::ActionItem::format_label(&label), secondary.get()))),
                disabled,
            ),
            Bumper::Stack {label, action: callback, secondary} => {
                NativeFooter::stack(
                    native, label.as_deref(), PelicanUi::callback(callback, theme),
                    secondary.map(action), disabled,
                )
            }
            Bumper::End {steps} => NativeFooter::stack_end(native, steps),
            Bumper::Home {first, second} => {
                NativeFooter::home(native, first.map(action), second.map(action), disabled)
            }
            Bumper::Alert {notice, action: link} => NativeFooter::alert(
                native, &notice, link.map(|(label, callback)| ActionData {
                    label, active: None, icon: Icons::Info,
                    on_click: PelicanUi::callback(callback, theme),
                }),
            ),
            Bumper::Input {placeholder, mut on_send, valid, attachments} => {
                let on_submit = move |ctx: &mut Context, draft: &mut chk::ComposerDraft| on_send(ctx, draft);
                if attachments {NativeFooter::input(native, &placeholder, on_submit, valid)}
                else {NativeFooter::text_input(native, &placeholder, on_submit, valid)}
            }
        })
    }

    pub fn native_list_item(&self, item: &chk::ListItem, theme: &Theme) -> NativeListItem {
        let native = &self.inner;
        NativeListItem::new(
            native,
            item.avatar.clone().map(|content| Avatar::new(native, content, None, AvatarSize::Md, None)),
            ListItemInfoLeft {
                title: TitleSubtitle::new(&item.title, Some(&item.subtitle)),
                description: None, flair: item.flair, badge: item.badge,
            },
            item.secondary.as_ref().map(|value| TitleSubtitle::new(value, Some("Details"))),
            None, item.action.is_some().then_some(Icons::Forward),
            PelicanUi::callback(item.action.as_ref().unwrap_or(&chk::Action::None).get(), theme),
        )
    }
}

impl DesignSystem for PelicanUi {
    fn new(config: chk::ChkTheme, assets: Assets) -> Self {
        PelicanUi {
            inner: match config {
                chk::ChkTheme::Dark(color) => NativeTheme::dark(&assets.inner, color),
                chk::ChkTheme::Light(color) => NativeTheme::light(&assets.inner, color),
                chk::ChkTheme::Auto(color) => NativeTheme::from(&assets.inner, color),
            },
        }
    }
    fn colors(&self) -> &ptsd::ColorResources {self.inner.colors()}
    fn image(&self, name: &str) -> Option<prism::hardware::Image> {
        self.inner.brand().images.get(name).cloned()
    }
    fn image_names(&self) -> Vec<String> {self.inner.brand().images.keys().cloned().collect()}
    fn with_image(&self, name: &str, image: prism::hardware::Image) -> Box<dyn DesignSystem> {
        let mut theme = self.inner.clone();
        theme.brand_mut().images.insert(name.into(), image);
        Box::new(PelicanUi {inner: theme})
    }
    fn fonts(&self) -> &ptsd::FontResources {self.inner.fonts()}
    fn page(
        &self, theme: &Theme, header: Header, content: Content,
        footer: Option<Bumper>, disabled: bool, edge_to_edge: bool,
    ) -> chk::PageSurface {
        let header = self.header(header, theme);
        let footer = footer.and_then(|footer| self.footer(footer, theme, disabled));
        chk::PageSurface::new(
            if edge_to_edge {NativePage::edge_to_edge(header, content, footer)}
                else {NativePage::new(header, content, footer)},
            |page| &page.content,
            |page| &mut page.content,
            |page, theme, header, footer| {
                let design = theme.downcast_ref::<PelicanUi>().unwrap();
                page.header = design.header(header, theme);
                if matches!(&footer, Some(Bumper::Input {..}))
                    && page.bumper.as_mut().and_then(|footer| footer.message_bar()).is_some() {
                    return;
                }
                page.bumper = footer.and_then(|footer| design.footer(footer, theme, false));
            },
            |page, disabled| {
                if let Some(footer) = &mut page.bumper {footer.disable(disabled);}
            },
            |page| {
                let field = page.bumper.as_mut()?.message_bar()?.field();
                Some((field.id(), field.has_focus()))
            },
            |page, ctx, old| {
                if let (Some(footer), Some(previous)) = (&mut page.bumper, &old.bumper) {
                    Drawable::retain(footer, ctx, previous);
                }
            },
        )
    }
    fn interface(&self, _: &Theme, ctx: &mut Context, roots: Vec<chk::RootInfo>, keyboard: Option<Box<dyn Drawable>>) -> Box<dyn Drawable> {
        Box::new(Interface::new(ctx, &self.inner, roots.into_iter().map(|root| match root.icon {
            chk::RootIcon::Icon(icon) => NativeRoot::icon(icon, &root.label, root.page, root.badge),
            chk::RootIcon::Avatar(avatar) => NativeRoot::avatar(avatar, &root.label, root.page, root.badge),
        }).collect(), keyboard))
    }
    fn slider_input(&self, _: &Theme, start: f32, label: Option<&str>, description: Option<&str>) -> Control {
        Control::new(
            native::Slider::new(
                &self.inner, start, label, description, |_: &mut Context, _: &NativeTheme, _: f32| {},
            ),
            |slider| State::Slider(slider.current_value()), None,
        )
    }
    fn text_input(&self, _: &Theme, id: Uuid, preset: Option<&str>, label: Option<&str>, placeholder: &str) -> Control {
        Control::new(
            // Form fields keep their full height; the surrounding page owns scrolling.
            Bin(
                Stack::new(
                    Offset::Start, Offset::Start, Size::Fit,
                    Size::custom(|heights| (heights[0].1, heights[0].1)), Padding::default(),
                ),
                TextInput::new(&self.inner, id, preset, label, Some(placeholder), None, None),
            ),
            |input| State::Text(input.1.value()),
            Some(|input, result| input.1.error(result.eval().map(|_| ()))),
        )
    }
    fn choice_input(&self, theme: &Theme, index: usize, items: Vec<(&str, &str, Box<dyn Callback>)>) -> Control {
        Control::new(
            RadioSelector::new(&self.inner, index, items.into_iter()
                .map(|(label, description, action)| (label, description, PelicanUi::callback(action, theme)))
                .collect()),
            |selector| State::Enumerator(selector.value()), None,
        )
    }
    fn number_input(&self, _: &Theme, kind: NumberVariant, instructions: &str, preset: Option<&str>, focused: bool) -> Control {
        Control::new(
            NumericalInput::new(&self.inner, instructions, match kind {
                NumberVariant::Currency => native::SlotDisplay::currency(&self.inner, preset),
                NumberVariant::Number => native::SlotDisplay::number(&self.inner, preset),
                NumberVariant::Date => native::SlotDisplay::date(&self.inner, preset),
                NumberVariant::Time => native::SlotDisplay::time(&self.inner, preset),
            }, focused),
            |input| State::Number(input.value()), Some(|input, result| input.error(result.eval())),
        )
    }
    fn keypad(&self, _: &Theme) -> Box<dyn Drawable> {Box::new(Keypad::new(&self.inner))}
    fn selection_input(
        &self, theme: &Theme, id: Uuid, label: &str, items: Vec<(ptsd::selection::SelectorItem, String)>,
        selected: Vec<String>, limit: usize, actions: Vec<chk::ActionItem>,
        chip_subtitles: bool, sort_by_title: bool,
    ) -> Control {
        Control::new(
            SelectionInput::with_actions(&self.inner, native::Selector::from_parts(
                id, label.into(), items, selected, limit, chip_subtitles, sort_by_title,
            ), actions.into_iter().map(|action| PelicanUi::action(action, theme)).collect()),
            |selector| State::Selection(selector.results()), None,
        )
    }
    fn scanner_input(&self, _: &Theme, preset: Option<String>, mut on_find: Box<dyn QrCodeFound>) -> Control {
        Control::new(
            QRCodeScanner::new(
                &self.inner, preset, Box::new(move |ctx: &mut Context, value: String| on_find(ctx, value)),
            ),
            |scanner| State::ScanCode(scanner.found()), None,
        )
    }
    fn text_view(&self, _: &Theme, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Md, NativeTextStyle::Primary, Align::Left, None, false,
        ))
    }
    fn instructions_view(&self, _: &Theme, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Md, NativeTextStyle::Secondary, Align::Center, None, false,
        ))
    }
    fn label_view(&self, _: &Theme, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::H5, NativeTextStyle::Heading, Align::Center, None, false,
        ))
    }
    fn field_label_view(&self, _: &Theme, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Md, NativeTextStyle::Heading, Align::Left, None, false,
        ))
    }
    fn confirmation_view(&self, _: &Theme, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::H4, NativeTextStyle::Heading, Align::Center, None, false,
        ))
    }
    fn caption_view(&self, _: &Theme, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Sm, NativeTextStyle::Secondary, Align::Center, None, false,
        ))
    }
    fn alert_view(&self, theme: &Theme, text: &str, action: Option<(String, Box<dyn Callback>)>) -> Box<dyn Drawable> {
        Box::new(Alert::danger(&self.inner, text, action.map(|(label, callback)| ActionData {
            label, active: None, icon: Icons::Info, on_click: PelicanUi::callback(callback, theme),
        })))
    }
    fn icon_view(&self, _: &Theme, icon: Icons, size: f32) -> Box<dyn Drawable> {
        Box::new(Icon::new(
            &self.inner, icon, Some(self.inner.colors().get(colors::Text::Heading)), size,
        ))
    }
    fn image_view(&self, _: &Theme, name: &str, width: f32) -> Box<dyn Drawable> {
        match self.inner.brand().images.get(name) {
            Some(image) => Box::new(AspectRatioImage::new(image.clone(), width)),
            None => Box::new(AspectRatioImage::svg(
                self.inner.brand().svgs.get(name).unwrap().clone(), width,
            )),
        }
    }
    fn data_text(
        &self, theme: &Theme, label: &str, data: Option<&str>, instructions: &str,
        actions: Option<Vec<chk::ActionItem>>,
    ) -> Box<dyn Drawable> {
        Box::new(DataItem::text(&self.inner, label, data, instructions, actions.map(|items| items.into_iter()
            .map(|action| PelicanUi::action(action, theme)).collect())))
    }
    fn data_table(
        &self, theme: &Theme, ctx: &mut Context, label: &str, items: Vec<(String, String)>,
        actions: Option<Vec<chk::ActionItem>>,
    ) -> Box<dyn Drawable> {
        Box::new(DataItem::table(&self.inner, label,
            native::ValueItem::collection(ctx, &self.inner,
                items.into_iter().map(|(title, data)| native::ValueItem {title, data}).collect()),
            actions.map(|actions| actions.into_iter().map(|action| PelicanUi::action(action, theme)).collect()),
        ))
    }
    fn data_list(
        &self, theme: &Theme, label: &str, instructions: Option<&str>,
        items: ContentChildren, actions: Option<Vec<chk::ActionItem>>,
    ) -> Box<dyn Drawable> {
        Box::new(DataItem::list(&self.inner, label, instructions, items, actions.map(|items| items.into_iter()
            .map(|action| PelicanUi::action(action, theme)).collect())))
    }
    fn currency_view(&self, _: &Theme, amount: Number, instructions: &str) -> Box<dyn Drawable> {
        Box::new(NumericalInput::display_currency(&self.inner, amount, instructions))
    }
    fn number_view(&self, _: &Theme, number: Number, instructions: &str) -> Box<dyn Drawable> {
        Box::new(NumericalInput::display_number(&self.inner, number, instructions))
    }
    fn list_section(
        &self, _: &Theme, label: Option<String>, instructions: Option<String>, items: ContentChildren,
    ) -> Box<dyn Drawable> {
        Box::new(ListItemSection::new(&self.inner, label, instructions, items))
    }
    fn qr_code(&self, _: &Theme, data: &str) -> Box<dyn Drawable> {
        Box::new(QRCode::new(&self.inner, data))
    }
    fn avatar_display(&self, _: &Theme, content: AvatarContent, flair: Option<(Icons, AvatarIconStyle)>) -> Box<dyn Drawable> {
        Box::new(Avatar::new(&self.inner, content, flair, AvatarSize::Xxl, None))
    }
    fn quick_actions(&self, theme: &Theme, offset: Offset, actions: Vec<chk::ActionItem>) -> Box<dyn Drawable> {
        Box::new(QuickActions::new(&self.inner, offset,
            actions.into_iter().map(|action| PelicanUi::action(action, theme)).collect()))
    }
    fn icon_actions(&self, theme: &Theme, actions: Vec<(Icons, Box<dyn Callback>)>) -> Box<dyn Drawable> {
        Box::new(IconButtonGroup::new(&self.inner, actions.into_iter()
            .map(|(icon, action)| (icon, PelicanUi::callback(action, theme))).collect()))
    }
    fn list_item(&self, theme: &Theme, item: &chk::ListItem) -> Box<dyn Drawable> {
        Box::new(self.native_list_item(item, theme))
    }
    fn avatar_input(
        &self, theme: &Theme, id: Uuid, content: AvatarContent,
        flair: Option<(Icons, AvatarIconStyle)>, action: Option<Box<dyn Callback>>,
    ) -> Control {
        Control::new(
            native::avatar::AvatarInput::new(&self.inner, id, content, flair,
                action.map(|action| PelicanUi::callback(action, theme))),
            |avatar| State::Avatar(avatar.content().clone()), None,
        )
    }
    fn photo_view(&self, _: &Theme, photo: &Photo) -> Box<dyn Drawable> {
        Box::new(native::MediaViewport::new(photo))
    }
    fn video_view(&self, _: &Theme, ctx: &mut Context, video: Video) -> Box<dyn Drawable> {
        Box::new(native::PlaybackView::new(ctx, &self.inner, video))
    }
    fn video_player(&self, _: &Theme, player: prism::hardware::Player, size: (u32, u32)) -> Box<dyn Drawable> {
        Box::new(native::PlaybackView::player(&self.inner, player, size))
    }
    fn camera_view(&self, _: &Theme, on_capture: Box<dyn PhotoCaptured>) -> Box<dyn Drawable> {
        Box::new(native::CameraView::new(&self.inner, on_capture))
    }
    fn message_group(&self, theme: &Theme, ctx: &mut Context, messages: Vec<MessageView>, group: bool, room: bool) -> Box<dyn Drawable> {
        Box::new(native::MessageGroups::new(ctx, &self.inner, messages.into_iter().map(|message| native::Message {
            body: message.body, timestamp: message.timestamp, author: PelicanUi::profile(message.author),
            status: message.status,
            show_info: message.show_info,
            media: Watch::new(message.media, async |media| {media.changed().await;}, |media| {
                let (state, progress) = media.clone().value();
                (state == MediaState::Checking, state == MediaState::Covered, progress)
            }),
            on_click: PelicanUi::callback(message.on_click, theme),
        }).collect(), group, room))
    }
    fn typing_panel(&self, _: &Theme, names: Watch<Vec<Option<String>>>) -> Box<dyn Drawable> {
        Box::new(native::TypingPanel::new(&self.inner, names))
    }
}

impl<A: chk::App> prism::Application for PelicanUi<chk::Application<A>> {
    fn name() -> String {A::name()}
    fn new(ctx: &mut Context) -> impl Drawable {
        Bin::controlled(chk::accounts::AccountHost::<A>::new(ctx))
    }
}
