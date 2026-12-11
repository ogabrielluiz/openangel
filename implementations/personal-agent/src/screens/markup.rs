use std::borrow::Cow;

#[derive(Default)]
pub(crate) struct Markup(String);

impl Markup {
    pub(crate) fn into_string(self) -> String {
        self.0
    }

    pub(super) fn join(parts: impl IntoIterator<Item = Self>, separator: &'static str) -> Self {
        let parts: Vec<_> = parts.into_iter().map(|part| part.0).collect();
        Self(parts.join(separator))
    }
}

pub(super) trait Slot {
    fn markup(&self) -> Cow<'_, str>;
}

impl Slot for Markup {
    fn markup(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.0)
    }
}

impl Slot for str {
    fn markup(&self) -> Cow<'_, str> {
        let mut escaped = String::with_capacity(self.len());
        for c in self.chars() {
            match c {
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                '"' => escaped.push_str("&quot;"),
                '\'' => escaped.push_str("&#x27;"),
                _ => escaped.push(c),
            }
        }
        Cow::Owned(escaped)
    }
}

impl Slot for String {
    fn markup(&self) -> Cow<'_, str> {
        self.as_str().markup()
    }
}

impl<T: Slot + ?Sized> Slot for &T {
    fn markup(&self) -> Cow<'_, str> {
        (*self).markup()
    }
}

impl Slot for usize {
    fn markup(&self) -> Cow<'_, str> {
        Cow::Owned(self.to_string())
    }
}

macro_rules! markup {
    ($template:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {
        crate::screens::markup::fragment(format!(
            concat!($template)
            $(, $name = crate::screens::markup::Slot::markup(&crate::screens::markup::markup!(@value $name $(= $value)?)))*
        ))
    };
    (@value $name:ident = $value:expr) => { $value };
    (@value $name:ident) => { $name };
}

pub(super) use markup;

pub(super) fn fragment(rendered: String) -> Markup {
    Markup(rendered)
}
