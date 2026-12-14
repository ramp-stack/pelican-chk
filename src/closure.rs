use prism::Context;
use ptsd::Validate;

use std::{fmt::Debug, future::Future, pin::Pin, ops::Range};

use crate::{Display, State, Theme, PageView, PageCallbacks};
use crate::form::{FormValues, FormComplete};

pub trait ValidityFn: Validate<State, Result<String, String>> {}
impl<V: Validate<State, Result<String, String>>> ValidityFn for V {}
dyn_clone::clone_trait_object!(ValidityFn);

impl Validate<State, Result<String, String>> for Box<dyn ValidityFn> {
    fn validate(&mut self, ctx: &mut Context, value: State) -> Result<String, String> {
        self.as_mut().validate(ctx, value)
    }
    fn change(&mut self) -> Pin<Box<dyn Future<Output = Option<()>> + '_>> {
        self.as_mut().change()
    }
}

impl std::fmt::Debug for dyn ValidityFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {write!(f, "Validity check...")}
}

pub trait ReviewItemGetter: FnMut(&FormValues) -> Vec<Display> + dyn_clone::DynClone + 'static {}
impl<F: FnMut(&FormValues) -> Vec<Display> + Clone + 'static> ReviewItemGetter for F {}
dyn_clone::clone_trait_object!(ReviewItemGetter);

impl std::fmt::Debug for dyn ReviewItemGetter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ReviewItemGetter")
    }
}

pub trait FormSubmit:
    FnMut(&mut Context, &FormValues) -> FormComplete + dyn_clone::DynClone + 'static {}
impl<F: FnMut(&mut Context, &FormValues) -> FormComplete + Clone + 'static> FormSubmit for F {}
dyn_clone::clone_trait_object!(FormSubmit);

impl std::fmt::Debug for dyn FormSubmit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FormSubmit Closure")
    }
}

macro_rules! callback {
    ($name:ident, $($signature:tt)+) => {
        pub trait $name: $($signature)+ + dyn_clone::DynClone + 'static {}
        impl<F: $($signature)+ + Clone + 'static> $name for F {}
        dyn_clone::clone_trait_object!($name);
        impl Debug for dyn $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(stringify!($name))
            }
        }
    };
}

callback!(Callback, FnMut(&mut Context, &Theme));
callback!(DisplayContent, Fn(&mut Context, &Theme, Range<usize>) -> Vec<crate::Display>);
callback!(PageLifecycle, Fn(&mut Context, &Theme, Option<Box<dyn Callback>>, usize) -> PageCallbacks);
callback!(PageEvent, FnMut(&mut Context, &mut PageView, &dyn prism::events::DynEvent) -> bool);
callback!(QrCodeFound, FnMut(&mut Context, String));

pub trait ValidFn: for<'a> Validate<&'a mut String, bool> {}
impl<V: for<'a> Validate<&'a mut String, bool>> ValidFn for V {}
dyn_clone::clone_trait_object!(ValidFn);
impl Debug for dyn ValidFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {f.write_str("ValidFn")}
}

impl ptsd::Validate<&mut String, bool> for Box<dyn ValidFn> {
    fn validate(&mut self, ctx: &mut Context, value: &mut String) -> bool {
        self.as_mut().validate(ctx, value)
    }
    fn change(&mut self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<()>> + '_>> {
        self.as_mut().change()
    }
}

