//! CSS's `:focus-visible`: when a focused control shows its focus ring.
//!
//! GPUI's own `.focus_visible(..)` shows it while the window's last input was a key, and
//! counts a mouse move as input, so nudging the pointer by a pixel hides the ring of a control
//! that keeps its focus. In a browser, and so in core-react, moving the pointer leaves the ring
//! alone. Here the last **press** decides: a key shows the ring, a mouse button hides it.
//!
//! [`register`] keeps each window's last press: a keystroke interceptor for the app, and a root
//! plugin on every [`Root`](gpui_base::Root) for the mouse. Components style their ring with
//! [`FocusVisible::focus_ring`] and never with GPUI's `.focus_visible(..)`.

use std::collections::HashMap;

use gpui::{
    App, Context, DispatchPhase, Global, InteractiveElement, IntoElement, MouseDownEvent, Render,
    StyleRefinement, Styled as _, Window, WindowId, canvas,
};
use gpui_base::RootPlugin;

/// Whether each window's last press was a key. A window with no press yet has no entry.
#[derive(Default)]
struct LastPress(HashMap<WindowId, bool>);

impl Global for LastPress {}

pub(crate) fn register(cx: &mut App) {
    cx.default_global::<LastPress>();
    cx.intercept_keystrokes(|_, window, cx| {
        // A modifier pressed alone is intercepted too, but GPUI doesn't count it as key input.
        if window.last_input_was_keyboard() {
            pressed(true, window, cx);
        }
    })
    .detach();
    cx.on_window_closed(|cx, id| {
        cx.global_mut::<LastPress>().0.remove(&id);
    })
    .detach();
    gpui_base::Root::register_plugin(cx, |_, _| MousePress);
}

/// Notes a press in `window`, redrawing it when that shows or hides the ring.
fn pressed(key: bool, window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if cx.global_mut::<LastPress>().0.insert(id, key) != Some(key) {
        window.refresh();
    }
}

/// Whether a focused control in `window` shows its ring now.
pub(crate) fn is_visible(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    (cx.try_global::<LastPress>())
        .and_then(|last| last.0.get(&id).copied())
        .unwrap_or_else(|| window.last_input_was_keyboard())
}

/// `focus-visible:` styles for a focusable element.
pub(crate) trait FocusVisible: InteractiveElement {
    /// Applies `style` while the element has focus, if `visible` ([`is_visible`]).
    fn focus_ring(
        self,
        visible: bool,
        style: impl FnOnce(StyleRefinement) -> StyleRefinement,
    ) -> Self
    where
        Self: Sized,
    {
        if visible { self.focus(style) } else { self }
    }
}

impl<E: InteractiveElement> FocusVisible for E {}

/// Notes every mouse press in its window, ahead of whatever the press lands on.
struct MousePress;

impl Render for MousePress {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        canvas(
            |_, _, _| {},
            |_, (), window, _| {
                window.on_mouse_event(|_: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        pressed(false, window, cx);
                    }
                });
            },
        )
        .absolute()
    }
}

impl RootPlugin for MousePress {}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};

    use super::*;
    use crate::components::test_support::render;
    use crate::icons::IconName;
    use crate::theme::Mode;
    use crate::*;

    /// Whether the last frame painted a focus ring: a `border-ring` border, or the fill a
    /// focused sidebar row paints under its ring, which has no border.
    fn rings(cx: &mut VisualTestContext) -> bool {
        let s = Mode::Light.semantic();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            (window.painted_quads().iter())
                .any(|quad| quad.border_color == s.ring || quad.background == s.sidebar.into())
        })
    }

    fn move_mouse(cx: &mut VisualTestContext, x: f32) {
        cx.simulate_mouse_move(point(px(x), px(400.)), None, Modifiers::default());
    }

    /// Tabs to the control `make` builds and checks its ring stays as the mouse moves and goes at
    /// a mouse press.
    fn check<E: IntoElement>(name: &str, cx: &mut TestAppContext, make: impl Fn() -> E + 'static) {
        let (cx, _) = render(cx, make);
        assert!(!rings(cx), "{name}: a ring at rest");
        cx.simulate_keystrokes("tab");
        assert!(rings(cx), "{name}: no ring after Tab");
        for x in [400., 400.4, 401., 480.] {
            move_mouse(cx, x);
            assert!(rings(cx), "{name}: the ring went as the mouse moved to {x}");
        }
        let away = point(px(480.), px(400.));
        cx.simulate_mouse_down(away, MouseButton::Left, Modifiers::default());
        assert!(!rings(cx), "{name}: a ring after a mouse press");
    }

    #[gpui::test]
    fn should_keep_every_controls_ring_until_a_mouse_press(cx: &mut TestAppContext) {
        cx.update(crate::init);
        check("Button", cx, || Button::new("b").label("B"));
        check("Checkbox", cx, || Checkbox::new("c"));
        check("RadioGroupItem", cx, || RadioGroupItem::new("r"));
        check("Switch", cx, || Switch::new("s"));
        check("Toggle", cx, || {
            Toggle::new("t")
                .variant(ToggleVariant::Outline)
                .icon(IconName::LetterB)
        });
        check("Select", cx, || {
            Select::new("s")
                .trigger(SelectTrigger::new().placeholder("Pick one"))
                .content(SelectContent::new().item(SelectItem::new("a", "A")))
        });
        check("Accordion", cx, || {
            Accordion::new("a").item(
                AccordionItem::new("one")
                    .trigger(AccordionTrigger::new("One"))
                    .content(AccordionContent::new()),
            )
        });
        check("Tabs", cx, || {
            Tabs::new("t")
                .default_value("one")
                .list(TabsList::new().trigger(TabsTrigger::new("one", "One")))
        });
        check("SidebarMenuButton", cx, || {
            SidebarMenuButton::new("m").label("Inbox")
        });
    }

    #[gpui::test]
    fn should_ring_when_the_mouse_moves_before_the_next_frame(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (cx, _) = render(cx, || Button::new("b").label("B"));
        cx.simulate_keystrokes("tab");
        move_mouse(cx, 400.);
        move_mouse(cx, 401.);
        assert!(rings(cx));
    }

    #[gpui::test]
    fn should_ring_again_at_a_key_after_a_click(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (cx, bounds) = render(cx, || Button::new("b").label("B"));
        cx.simulate_click(bounds.center(), Modifiers::default());
        move_mouse(cx, 400.);
        assert!(!rings(cx), "the click focused it");
        cx.simulate_keystrokes("a");
        assert!(rings(cx));
    }

    #[gpui::test]
    fn should_keep_each_windows_last_press_apart(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let mut other = cx.clone();
        let (first, _) = render(cx, || Button::new("b").label("B"));
        first.simulate_keystrokes("tab");
        let (second, bounds) = render(&mut other, || Button::new("b").label("B"));
        second.simulate_click(bounds.center(), Modifiers::default());
        assert!(!rings(second));
        assert!(rings(first));
    }
}
