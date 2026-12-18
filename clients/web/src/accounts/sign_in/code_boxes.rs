use leptos::prelude::*;
use leptos::{IntoView, ev, html};

const CODE_LENGTH: usize = 6;

/// The field a code is typed into, shown as one box for each digit.
/// Only digits are kept, and no more than a code has.
pub(crate) fn field(
    label: impl Fn() -> String + Send + Sync + 'static,
    code: RwSignal<String>,
) -> impl IntoView {
    let focused = RwSignal::new(false);

    html::label().class("field").child((
        html::span().child(label),
        html::div().class("code-boxes").child((
            html::input()
                .r#type("text")
                .attr("inputmode", "numeric")
                .attr("autocomplete", "one-time-code")
                .required(true)
                .prop("value", move || code.get())
                .on(ev::input, move |event| {
                    code.set(digits_of(&event_target_value(&event)))
                })
                .on(ev::focus, move |_| focused.set(true))
                .on(ev::blur, move |_| focused.set(false)),
            (0..CODE_LENGTH)
                .map(|place| {
                    html::span()
                        .class("code-box")
                        .class(("next", move || focused.get() && code.get().len() == place))
                        .attr("aria-hidden", "true")
                        .child(move || code.get().chars().nth(place).map(String::from))
                })
                .collect_view(),
        )),
    ))
}

fn digits_of(typed: &str) -> String {
    typed
        .chars()
        .filter(char::is_ascii_digit)
        .take(CODE_LENGTH)
        .collect()
}

/// Whether the code typed has all its digits.
pub(crate) fn is_whole(code: &str) -> bool {
    code.len() == CODE_LENGTH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_digits_count_in_a_code_however_it_was_pasted() {
        // expect: spaces and letters are dropped from a code
        assert_eq!(digits_of("123 456"), "123456");
        assert_eq!(digits_of("12ab34"), "1234");
        // and: digits past the sixth
        assert_eq!(
            digits_of("1234567"),
            "123456",
            "a code is six digits, and a seventh is a slip of the finger"
        );
    }

    #[test]
    fn a_code_is_whole_at_six_digits_and_not_before() {
        // expect: five digits are not a whole code and six are
        assert!(!is_whole("12345"));
        assert!(is_whole("123456"));
    }
}
