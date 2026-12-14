use prism::Context;
use std::fmt::Debug;

use crate::{AvatarContent, Icons, ProfileView, Watch, Theme, Callback, SendFn, ValidFn};

#[derive(Debug, Clone)]
pub struct HeaderIcon {
    pub icon: Icons,
    pub action: crate::Action,
    pub badge: Watch<bool>,
}

#[derive(Debug, Clone)]
pub enum Header {
    Stack {title: String, icon: Option<HeaderIcon>},
    End {title: String},
    Home {title: String, icon: Option<HeaderIcon>},
    Leading {title: String, icon: Option<HeaderIcon>},
    Messaging {
        title: String, profiles: Vec<ProfileView>, avatar: Option<AvatarContent>,
        steps: usize, info: Option<Box<dyn Callback>>,
    },
}

impl Header {
    pub fn for_page(mut self, is_root: bool, end: bool, steps: usize) -> Header {
        if let Header::Messaging {steps: count, ..} = &mut self {*count = steps;}
        match self {
            Header::Stack {title, icon} if is_root => Header::Home {title, icon},
            Header::End {title} if is_root => Header::Home {title, icon: None},
            Header::Stack {title, ..} if end => Header::End {title},
            header => header,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Header::Stack {title, ..} | Header::End {title} | Header::Home {title, ..}
            | Header::Leading {title, ..} | Header::Messaging {title, ..} => title,
        }
    }

    pub fn stack(title: &str, icon: Option<HeaderIcon>) -> Self {
        Header::Stack {title: title.into(), icon}
    }
    pub fn stack_end(title: &str) -> Self {Header::End {title: title.into()}}
    pub fn home(title: &str, icon: Option<HeaderIcon>) -> Self {
        Header::Home {title: title.into(), icon}
    }
    pub fn home_leading(title: &str, icon: Option<HeaderIcon>) -> Self {
        Header::Leading {title: title.into(), icon}
    }
    pub fn messaging(title: String, profiles: Vec<ProfileView>, avatar: Option<AvatarContent>, steps: usize, info: Option<Box<dyn Callback>>) -> Self {
        Header::Messaging {title, profiles, avatar, steps, info}
    }
}

#[derive(Debug, Clone)]
pub enum Bumper {
    Default,
    Custom {label: String, action: crate::Action, secondary: Option<(String, crate::Action)>},
    Done,
    None,
    Stack {
        label: Option<String>, action: Box<dyn Callback>,
        secondary: Option<(String, Box<dyn Callback>)>,
    },
    End {steps: Option<usize>},
    Home {first: Option<(String, Box<dyn Callback>)>, second: Option<(String, Box<dyn Callback>)>},
    Alert {notice: String, action: Option<(String, Box<dyn Callback>)>},
    Input {
        placeholder: String, on_send: Box<dyn SendFn>, valid: Box<dyn ValidFn>, attachments: bool,
    },
}

impl Bumper {
    pub fn resolve(&self, is_root: bool, next: Option<Box<dyn Callback>>, flow_len: usize) -> Option<Bumper> {
        match self.clone() {
            Bumper::Custom { label, action, secondary } => {
                let on_click = match next {
                    Some(mut next) => Box::new(move |ctx: &mut Context, theme: &Theme| {
                        (action.clone().get())(ctx, theme);
                        next(ctx, theme);
                    }) as Box<dyn Callback>,
                    None => Box::new(move |ctx: &mut Context, theme: &Theme| {
                        (action.clone().get())(ctx, theme)
                    }) as Box<dyn Callback>,
                };
                let secondary = secondary.map(|(label, action)| {
                    (
                        crate::ActionItem::format_label(&label),
                        Box::new(move |ctx: &mut Context, theme: &Theme| {
                            (action.clone().get())(ctx, theme);
                            if !is_root {ctx.emit(ptsd::navigation::NavigationEvent::Pop);}
                        }) as Box<dyn Callback>,
                    )
                });
                Some(Bumper::stack(Some(&crate::ActionItem::format_label(&label)), on_click, secondary))
            }
            Bumper::Default => match next {
                Some(next) => Some(Bumper::stack(None, next, None)),
                None => {
                    Some(Bumper::stack_end(Some(flow_len)))
                }
            },
            Bumper::Done => {
                Some(Bumper::stack_end(Some(flow_len)))
            }
            Bumper::None => None,
            footer => Some(footer),
        }
    }

    pub fn custom(label: &str, action: crate::Action) -> Self {
        Bumper::Custom { label: label.to_string(), action, secondary: None }
    }

    pub fn double(l1: &str, a1: crate::Action, l2: &str, a2: crate::Action) -> Self {
        Bumper::Custom { label: l1.to_string(), action: a1, secondary: Some((l2.to_string(), a2)) }
    }

    pub fn stack(label: Option<&str>, action: Box<dyn Callback>, secondary: Option<(String, Box<dyn Callback>)>) -> Self {
        Bumper::Stack {label: label.map(str::to_owned), action, secondary}
    }
    pub fn stack_end(steps: Option<usize>) -> Self {Bumper::End {steps}}
    pub fn home(first: Option<(String, Box<dyn Callback>)>, second: Option<(String, Box<dyn Callback>)>) -> Self {
        Bumper::Home {first, second}
    }
    pub fn alert(notice: &str) -> Self {Bumper::Alert {notice: notice.into(), action: None}}
    pub fn input(placeholder: &str, on_send: impl SendFn, valid: impl ValidFn) -> Self {
        Bumper::Input {
            placeholder: placeholder.into(), on_send: Box::new(on_send), valid: Box::new(valid),
            attachments: true,
        }
    }
    pub fn text_input(placeholder: &str, on_send: impl SendFn, valid: impl ValidFn) -> Self {
        Bumper::Input {
            placeholder: placeholder.into(), on_send: Box::new(on_send), valid: Box::new(valid),
            attachments: false,
        }
    }
}
