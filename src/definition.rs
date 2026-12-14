use ptsd::media::PhotoMedia;
use prism::hardware::Data;
use prism::Context;
use prism::hardware::{Image, ImageFormat};
use uuid::Uuid;

use crate::{self as native, State, Theme};
use crate::{PelicanUi, ArchiveStorage, Moderation};

impl From<Vec<chk::Step>> for native::Flow {
    fn from(flow: Vec<chk::Step>) -> Self {
        let flow = std::rc::Rc::new(flow);
        let mut first = 0;
        native::Flow(flow.iter().cloned().enumerate().map(|(index, step)| {
            match step {
                chk::Step::Form {title, items, submit} => {
                    let offset = first;
                    first += items.len();
                    let flow = flow.clone();
                    native::Page::Form {
                        title: Some(title), submit_label: Some(submit.label().into()), first: offset,
                        items: items.into_iter().map(PelicanUi::field).collect(),
                        on_submit: Some(Box::new(move |_: &mut Context, values: &native::FormValues| {
                            let values: Vec<_> = chk::Step::fields(&flow, index).enumerate().map(|(index, field)| {
                                PelicanUi::answer(&field.input, values.get(index).unwrap().clone())
                            }).collect();
                            match chk::Step::submit(&flow, index, chk::FormValues::from(values)) {
                                Ok(result) => native::FormComplete::from_definition(result),
                                Err(_) => native::FormComplete::Stay,
                            }
                        })),
                    }
                }
                content => native::Page::from(content),
            }
        }).collect())
    }
}

impl From<chk::Step> for native::Page {
    fn from(page: chk::Step) -> Self {
        match page {
            chk::Step::Content {title, items, actions} => {
                let mut items: Vec<_> = items.into_iter().map(native::Display::from).collect();
                if !actions.is_empty() {
                    items.push(native::Display::actions(actions.into_iter().map(|action| {
                        native::ActionItem::new(native::Action::from(action.clone()), action.label(), native::Icons::Forward)
                    }).collect(), false));
                }
                native::Page::display(&title, items, None, native::Bumper::Default, native::Offset::Start)
            }
            chk::Step::Form {ref title, ref items, ref submit} => {
                let (title, label) = (title.clone(), submit.label().to_owned());
                let fields = items.iter().cloned().map(PelicanUi::field).collect();
                native::Page::Form {
                    title: Some(title), submit_label: Some(label), items: fields, first: 0,
                    on_submit: Some(Box::new(move |_: &mut Context, values: &native::FormValues| {
                        let chk::Step::Form {items, ..} = &page else {return native::FormComplete::Stay;};
                        let values: Vec<_> = items.iter().enumerate().map(|(index, field)| {
                            PelicanUi::answer(&field.input, values.get(index).unwrap().clone())
                        }).collect();
                        match chk::Step::submit(std::slice::from_ref(&page), 0, chk::FormValues::from(values)) {
                            Ok(result) => native::FormComplete::from_definition(result),
                            Err(_) => native::FormComplete::Stay,
                        }
                    })),
                }
            }
        }
    }
}

impl From<chk::Display> for native::Display {
    fn from(display: chk::Display) -> Self {
        match display {
            chk::Display::Text(text) => native::Display::text(&text),
            chk::Display::Instructions(text) => native::Display::instructions(&text),
            chk::Display::Label(text) => native::Display::label(&text),
            chk::Display::Confirmation(text) => native::Display::confirmation_message(&text),
            chk::Display::Value {label, value} => native::Display::cta(&label, None, &value, vec![]),
            chk::Display::List {label, items} => native::Display::list(Some(&label), items.into_iter().map(|item| {
                native::ListItem::plain(&item.title, &item.description, None,
                    item.action.map(native::Action::from), false, None)
            }).collect(), None),
            chk::Display::Table {label, rows} => native::Display::table(&label, rows, None),
            chk::Display::Image(image) => native::Display::Photo(
                ptsd::media::Photo::from_image(&Image::read(image.bytes.as_slice()).unwrap()).unwrap(),
            ),
        }
    }
}

impl PelicanUi {
    pub fn field(field: chk::FormItem) -> native::FormItem {
        let input = match &field.input {
            chk::Input::Text {preset} => native::Input::text(
                Uuid::new_v4(), &field.title, None, true, Some(preset.clone()), None,
            ),
            chk::Input::Number {preset} => native::Input::number_with_preset(
                native::NumberVariant::Number, &field.title, preset.map(|value| value.to_string()).as_deref(),
            ),
            chk::Input::Choice {options, selected} => native::Input::selection(
                Uuid::new_v4(), &field.title,
                options.iter().enumerate().map(|(index, label)| {
                    (native::ListItem::plain(label, "", None, None, false, None), index.to_string())
                }).collect(), selected.iter().map(usize::to_string).collect(), 1, vec![], false, false,
            ),
            chk::Input::Selection {options, selected} => native::Input::selection(
                Uuid::new_v4(), &field.title,
                options.iter().enumerate().map(|(index, label)| {
                    (native::ListItem::plain(label, "", None, None, false, None), index.to_string())
                }).collect(), selected.iter().map(usize::to_string).collect(), options.len(), vec![], false, false,
            ),
            chk::Input::Toggle {preset} => native::Input::enumerator_with_preset(
                vec![("No".into(), String::new()), ("Yes".into(), String::new())], usize::from(*preset),
            ),
            chk::Input::Image {preset} => native::Input::avatar_picker(
                preset.as_ref().map(|image| native::AvatarContent::image(Image::read(image.bytes.as_slice()).unwrap()))
                    .unwrap_or_default(), None,
            ),
        };
        native::FormItem::new(&field.title.clone(), input, Box::new(move |_: &mut Context, value: State| {
            field.validate(PelicanUi::answer(&field.input, value)).map(|_| String::new())
        }))
    }

    pub fn answer(input: &chk::Input, value: State) -> chk::State {
        match value {
            State::Text(value) | State::Number(value) => chk::State::Text(value),
            State::Enumerator(index) => chk::State::Toggle(index != 0),
            State::Selection(values) => {
                if matches!(input, chk::Input::Choice {..}) {
                    values.first().map(|index| chk::State::Choice(index.parse().unwrap()))
                        .unwrap_or_else(|| chk::State::Text(String::new()))
                } else {chk::State::Selection(values.iter().map(|index| index.parse().unwrap()).collect())}
            }
            State::Avatar(native::AvatarContent::Image(image)) => {
                let mut bytes = Vec::new();
                image.write(&mut bytes, ImageFormat::Png).unwrap();
                chk::State::Attachment(Some(chk::Attachment {
                    name: String::new(), media_type: "image/png".into(), bytes,
                }))
            }
            State::Avatar(_) => chk::State::Attachment(None),
            State::ScanCode(value) => chk::State::Text(value.unwrap_or_default()),
            State::Slider(value) => chk::State::Number(value.into()),
        }
    }

    pub fn application(app: impl chk::App + 'static, ctx: &mut Context, theme: &Theme) -> Box<dyn prism::drawable::Drawable> {
        let display_theme = theme.clone();
        crate::application::Application::interface(ctx, theme, app.terms(), move |ctx| {
            let roots = app.roots().into_iter().map(|root| native::RootInfo::icon(
                ctx, &display_theme, native::Icons::Info, &root.label, native::Page::from(root.step), false,
            )).collect();
            display_theme.interface(ctx, roots, None)
        })
    }
}

impl PelicanUi {
    pub fn execute(action: &chk::Action, ctx: &Context) -> chk::FormComplete {
        match action {
            chk::Action::Copy {data} => {
                ctx.hardware.set_clipboard(&Data::Text(data.clone()));
                chk::FormComplete::Continue
            }
            chk::Action::Share {data} => {
                ctx.hardware.share(&Data::Text(data.clone()));
                chk::FormComplete::Continue
            }
            _ => action.execute(
                &ctx.air, &chk::FormValues::default(), Moderation::restriction(ctx).is_none(),
                |archive| archive.save(ctx),
            ),
        }
    }
}
