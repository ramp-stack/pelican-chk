use crate::*;
use crate::moderation::MediaState;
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


#[derive(Debug, Clone)]
pub struct PelicanUi {
    inner: NativeTheme,
}

impl PelicanUi {
    pub fn branded(config: crate::Appearance, assets: Assets, icons: Vec<(Icons, Svg)>, wordmark_width: f32) -> Self {
        let (color, dark) = match config {
            crate::Appearance::Dark(color) => (color, Some(true)),
            crate::Appearance::Light(color) => (color, Some(false)),
            crate::Appearance::Auto(color) => (color, None),
        };
        PelicanUi {inner: NativeTheme::branded(&assets.inner, color, dark, icons, wordmark_width)}
    }

    pub fn native_theme(&self) -> &NativeTheme {&self.inner}

    pub fn callback(mut action: Box<dyn Callback>, theme: &Theme) -> Box<dyn NativeCallback> {
        let theme = theme.clone();
        Box::new(move |ctx: &mut Context, _: &NativeTheme| action(ctx, &theme))
    }

    pub fn action(action: crate::ActionItem, theme: &Theme) -> ActionData {
        ActionData {
            label: crate::ActionItem::format_label(&action.1),
            active: action.2.as_deref().map(crate::ActionItem::format_label), icon: action.3,
            on_click: PelicanUi::callback(action.0.get(), theme),
        }
    }

    pub fn header(&self, header: Header) -> NativeHeader {
        let native = &self.inner;
        let action = |icon: Option<HeaderIcon>| icon.map(|icon| {
            (Some((icon.icon, PelicanUi::callback(icon.action.get(), self))), icon.badge)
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
                    native, title, profiles, avatar, steps,
                    info.map(|action| PelicanUi::callback(action, self)),
                )
            }
        }
    }

    pub fn footer(&self, footer: Bumper, disabled: bool) -> Option<NativeFooter> {
        let native = &self.inner;
        let action = |(label, action): (_, Box<dyn Callback>)| {
            (label, PelicanUi::callback(action, self))
        };
        Some(match footer {
            Bumper::None => return None,
            Bumper::Default | Bumper::Done => NativeFooter::stack_end(native, None),
            Bumper::Custom {label, action: primary, secondary} => NativeFooter::stack(
                native, Some(&crate::ActionItem::format_label(&label)), PelicanUi::callback(primary.get(), self),
                secondary.map(|(label, secondary)| action((crate::ActionItem::format_label(&label), secondary.get()))),
                disabled,
            ),
            Bumper::Stack {label, action: callback, secondary} => {
                NativeFooter::stack(
                    native, label.as_deref(), PelicanUi::callback(callback, self),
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
                    on_click: PelicanUi::callback(callback, self),
                }),
            ),
            Bumper::Input {placeholder, mut on_send, valid, attachments} => {
                let on_submit = move |ctx: &mut Context, draft: &mut crate::ComposerDraft| on_send(ctx, draft);
                if attachments {NativeFooter::input(native, &placeholder, on_submit, valid)}
                else {NativeFooter::text_input(native, &placeholder, on_submit, valid)}
            }
        })
    }

    pub fn native_list_item(&self, item: &crate::ListItem) -> NativeListItem {
        let native = &self.inner;
        NativeListItem::new(
            native,
            item.content.avatar.clone().map(|content| Avatar::new(native, content, None, AvatarSize::Md, None)),
            ListItemInfoLeft {
                title: TitleSubtitle::new(&item.content.title, Some(&item.content.subtitle)),
                description: None, flair: item.content.flair, badge: item.content.badge,
            },
            item.content.secondary.as_ref().map(|value| TitleSubtitle::new(value, Some("Details"))),
            None, item.action.is_some().then_some(Icons::Forward),
            PelicanUi::callback(item.action.as_ref().unwrap_or(&crate::Action::None).get(), self),
        )
    }
}

impl PelicanUi {
    pub fn new(config: crate::Appearance, assets: Assets) -> Self {
        PelicanUi {
            inner: match config {
                crate::Appearance::Dark(color) => NativeTheme::dark(&assets.inner, color),
                crate::Appearance::Light(color) => NativeTheme::light(&assets.inner, color),
                crate::Appearance::Auto(color) => NativeTheme::from(&assets.inner, color),
            },
        }
    }
    pub fn colors(&self) -> &ptsd::ColorResources {self.inner.colors()}
    pub fn image(&self, name: &str) -> Option<prism::hardware::Image> {
        self.inner.brand().images.get(name).cloned()
    }
    pub fn image_names(&self) -> Vec<String> {self.inner.brand().images.keys().cloned().collect()}
    pub fn with_image(&self, name: &str, image: prism::hardware::Image) -> Self {
        let mut theme = self.inner.clone();
        theme.brand_mut().images.insert(name.into(), image);
        PelicanUi {inner: theme}
    }
    pub fn fonts(&self) -> &ptsd::FontResources {self.inner.fonts()}
    #[allow(clippy::too_many_arguments, reason = "Page setup is supplied directly at construction.")]
    pub fn page(
        &self, ctx: &mut Context, header: Header, content: Content, footer: Option<Bumper>,
        disabled: bool, identity: Option<String>, on_event: Option<Box<dyn PageEvent>>,
        on_show: Option<Box<dyn ptsd::utils::Callback>>,
        on_create: Option<prism::events::ListenCallback<PageView>>, edge_to_edge: bool,
    ) -> PageView {
        let header = self.header(header);
        let footer = footer.and_then(|footer| self.footer(footer, disabled));
        PageView::new(ctx,
            if edge_to_edge {NativePage::edge_to_edge(header, content, footer)}
                else {NativePage::new(header, content, footer)},
            identity, on_event, on_show, on_create,
        )
    }
    pub fn interface(&self, ctx: &mut Context, roots: Vec<crate::RootInfo>, keyboard: Option<Box<dyn Drawable>>) -> Box<dyn Drawable> {
        Box::new(Interface::new(ctx, &self.inner, roots.into_iter().map(|root| match root.icon {
            crate::RootIcon::Icon(icon) => NativeRoot::icon(icon, &root.label, root.page, root.badge),
            crate::RootIcon::Avatar(avatar) => NativeRoot::avatar(avatar, &root.label, root.page, root.badge),
        }).collect(), keyboard))
    }
    pub fn slider_input(&self, start: f32, label: Option<&str>, description: Option<&str>) -> Control {
        Control::new(
            native::Slider::new(
                &self.inner, start, label, description, |_: &mut Context, _: &NativeTheme, _: f32| {},
            ),
            |slider| State::Slider(slider.current_value()), None,
        )
    }
    pub fn text_input(&self, id: Uuid, preset: Option<&str>, label: Option<&str>, placeholder: &str) -> Control {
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
            Some(|input, result| input.1.error(result.clone().map(|_| ()))),
        )
    }
    pub fn choice_input(&self, index: usize, items: Vec<(&str, &str, Box<dyn Callback>)>) -> Control {
        Control::new(
            RadioSelector::new(&self.inner, index, items.into_iter()
                .map(|(label, description, action)| (label, description, PelicanUi::callback(action, self)))
                .collect()),
            |selector| State::Enumerator(selector.value()), None,
        )
    }
    pub fn number_input(&self, kind: NumberVariant, instructions: &str, preset: Option<&str>, focused: bool) -> Control {
        Control::new(
            NumericalInput::new(&self.inner, instructions, match kind {
                NumberVariant::Currency => native::SlotDisplay::currency(&self.inner, preset),
                NumberVariant::Number => native::SlotDisplay::number(&self.inner, preset),
                NumberVariant::Date => native::SlotDisplay::date(&self.inner, preset),
                NumberVariant::Time => native::SlotDisplay::time(&self.inner, preset),
            }, focused),
            |input| State::Number(input.value()), Some(|input, result| input.error(result.clone())),
        )
    }
    pub fn keypad(&self) -> Box<dyn Drawable> {Box::new(Keypad::new(&self.inner))}
    pub fn selection_input(
        &self, id: Uuid, label: &str, items: Vec<(ptsd::selection::SelectorItem, String)>,
        selected: Vec<String>, limit: usize, actions: Vec<crate::ActionItem>,
        chip_subtitles: bool, sort_by_title: bool,
    ) -> Control {
        Control::new(
            SelectionInput::with_actions(&self.inner, native::Selector::from_parts(
                id, label.into(), items, selected, limit, chip_subtitles, sort_by_title,
            ), actions.into_iter().map(|action| PelicanUi::action(action, self)).collect()),
            |selector| State::Selection(selector.results()), None,
        )
    }
    pub fn scanner_input(&self, preset: Option<String>, mut on_find: Box<dyn QrCodeFound>) -> Control {
        Control::new(
            QRCodeScanner::new(
                &self.inner, preset, Box::new(move |ctx: &mut Context, value: String| on_find(ctx, value)),
            ),
            |scanner| State::ScanCode(scanner.found()), None,
        )
    }
    pub fn text_view(&self, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Md, NativeTextStyle::Primary, Align::Left, None, false,
        ))
    }
    pub fn instructions_view(&self, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Md, NativeTextStyle::Secondary, Align::Center, None, false,
        ))
    }
    pub fn label_view(&self, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::H5, NativeTextStyle::Heading, Align::Center, None, false,
        ))
    }
    pub fn field_label_view(&self, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Md, NativeTextStyle::Heading, Align::Left, None, false,
        ))
    }
    pub fn confirmation_view(&self, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::H4, NativeTextStyle::Heading, Align::Center, None, false,
        ))
    }
    pub fn caption_view(&self, text: &str) -> Box<dyn Drawable> {
        Box::new(Text::linked(
            &self.inner, text, TextSize::Sm, NativeTextStyle::Secondary, Align::Center, None, false,
        ))
    }
    pub fn alert_view(&self, text: &str, action: Option<(String, Box<dyn Callback>)>) -> Box<dyn Drawable> {
        Box::new(Alert::danger(&self.inner, text, action.map(|(label, callback)| ActionData {
            label, active: None, icon: Icons::Info, on_click: PelicanUi::callback(callback, self),
        })))
    }
    pub fn icon_view(&self, icon: Icons, size: f32) -> Box<dyn Drawable> {
        Box::new(Icon::new(
            &self.inner, icon, Some(self.inner.colors().get(colors::Text::Heading)), size,
        ))
    }
    pub fn image_view(&self, name: &str, width: f32) -> Box<dyn Drawable> {
        match self.inner.brand().images.get(name) {
            Some(image) => Box::new(AspectRatioImage::new(image.clone(), width)),
            None => Box::new(AspectRatioImage::svg(
                self.inner.brand().svgs.get(name).unwrap().clone(), width,
            )),
        }
    }
    pub fn data_text(
        &self, label: &str, data: Option<&str>, instructions: &str,
        actions: Option<Vec<crate::ActionItem>>,
    ) -> Box<dyn Drawable> {
        Box::new(DataItem::text(&self.inner, label, data, instructions, actions.map(|items| items.into_iter()
            .map(|action| PelicanUi::action(action, self)).collect())))
    }
    pub fn data_table(
        &self, ctx: &mut Context, label: &str, items: Vec<(String, String)>,
        actions: Option<Vec<crate::ActionItem>>,
    ) -> Box<dyn Drawable> {
        Box::new(DataItem::table(&self.inner, label,
            native::ValueItem::collection(ctx, &self.inner,
                items.into_iter().map(|(title, data)| native::ValueItem {title, data}).collect()),
            actions.map(|actions| actions.into_iter().map(|action| PelicanUi::action(action, self)).collect()),
        ))
    }
    pub fn data_list(
        &self, label: &str, instructions: Option<&str>,
        items: ContentChildren, actions: Option<Vec<crate::ActionItem>>,
    ) -> Box<dyn Drawable> {
        Box::new(DataItem::list(&self.inner, label, instructions, items, actions.map(|items| items.into_iter()
            .map(|action| PelicanUi::action(action, self)).collect())))
    }
    pub fn currency_view(&self, amount: Number, instructions: &str) -> Box<dyn Drawable> {
        Box::new(NumericalInput::display_currency(&self.inner, amount, instructions))
    }
    pub fn number_view(&self, number: Number, instructions: &str) -> Box<dyn Drawable> {
        Box::new(NumericalInput::display_number(&self.inner, number, instructions))
    }
    pub fn list_section(
        &self, label: Option<String>, instructions: Option<String>, items: ContentChildren,
    ) -> Box<dyn Drawable> {
        Box::new(ListItemSection::new(&self.inner, label, instructions, items))
    }
    pub fn qr_code(&self, data: &str) -> Box<dyn Drawable> {
        Box::new(QRCode::new(&self.inner, data))
    }
    pub fn avatar_display(&self, content: AvatarContent, flair: Option<(Icons, AvatarIconStyle)>) -> Box<dyn Drawable> {
        Box::new(Avatar::new(&self.inner, content, flair, AvatarSize::Xxl, None))
    }
    pub fn quick_actions(&self, offset: Offset, actions: Vec<crate::ActionItem>) -> Box<dyn Drawable> {
        Box::new(QuickActions::new(&self.inner, offset,
            actions.into_iter().map(|action| PelicanUi::action(action, self)).collect()))
    }
    pub fn icon_actions(&self, actions: Vec<(Icons, Box<dyn Callback>)>) -> Box<dyn Drawable> {
        Box::new(IconButtonGroup::new(&self.inner, actions.into_iter()
            .map(|(icon, action)| (icon, PelicanUi::callback(action, self))).collect()))
    }
    pub fn list_item(&self, item: &crate::ListItem) -> Box<dyn Drawable> {
        Box::new(self.native_list_item(item))
    }
    pub fn avatar_input(
        &self, id: Uuid, content: AvatarContent,
        flair: Option<(Icons, AvatarIconStyle)>, action: Option<Box<dyn Callback>>,
    ) -> Control {
        Control::new(
            native::avatar::AvatarInput::new(&self.inner, id, content, flair,
                action.map(|action| PelicanUi::callback(action, self))),
            |avatar| State::Avatar(avatar.content().clone()), None,
        )
    }
    pub fn photo_view(&self, photo: &Photo) -> Box<dyn Drawable> {
        Box::new(native::MediaViewport::new(photo))
    }
    pub fn video_view(&self, ctx: &mut Context, video: Video) -> Box<dyn Drawable> {
        Box::new(native::PlaybackView::new(ctx, &self.inner, video))
    }
    pub fn video_player(&self, player: prism::hardware::Player, size: (u32, u32)) -> Box<dyn Drawable> {
        Box::new(native::PlaybackView::player(&self.inner, player, size))
    }
    pub fn camera_view(&self, on_capture: Box<dyn PhotoCaptured>) -> Box<dyn Drawable> {
        Box::new(native::CameraView::new(&self.inner, on_capture))
    }
    pub fn message_group(&self, ctx: &mut Context, messages: Vec<MessageView>, group: bool, room: bool) -> Box<dyn Drawable> {
        Box::new(native::MessageGroups::new(ctx, &self.inner, messages.into_iter().map(|message| native::Message {
            body: message.body, timestamp: message.timestamp, author: message.author,
            status: message.status,
            show_info: message.show_info,
            media: Watch::new(message.media, async |media| {media.changed().await;}, |media| {
                let (state, progress) = media.clone().value();
                (state == MediaState::Checking, state == MediaState::Covered, progress)
            }),
            on_click: PelicanUi::callback(message.on_click, self),
        }).collect(), group, room))
    }
    pub fn typing_panel(&self, names: Watch<Vec<Option<String>>>) -> Box<dyn Drawable> {
        Box::new(native::TypingPanel::new(&self.inner, names))
    }
}

impl<A: crate::App> prism::Application for crate::accounts::AccountHost<A> {
    fn name() -> String {A::name()}
    fn new(ctx: &mut Context) -> impl Drawable {
        Bin::controlled(crate::accounts::AccountHost::<A>::new(ctx))
    }
}
