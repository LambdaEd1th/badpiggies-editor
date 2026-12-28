use super::*;

pub(super) fn height() -> f32 {
    if window().width.0 <= 900. { 46. } else { 40. }
}

pub(super) fn row(p: Palette, title: String, control: impl IntoElement) -> View {
    view()
        .min_w(px(0.))
        .flex_row()
        .gap(px(9.))
        .items_center()
        .child(
            label(title, p.muted, 13.)
                .flex_shrink_0()
                .w(px(if window().width.0 <= 560. { 78. } else { 86. })),
        )
        .child(view().min_w(px(0.)).flex_1().child(control))
}

pub(super) fn text_field(
    p: Palette,
    title: String,
    get: impl Fn() -> String + 'static,
    set: impl Fn(&str) + 'static,
) -> View {
    row(
        p,
        title.clone(),
        nsh_base::input()
            .label(title)
            .h(px(height()))
            .px(px(10.))
            .min_w(px(0.))
            .rounded(px(12.))
            .focus_within(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
            .bg(rgb(p.control))
            .text_color(rgb(p.ink))
            .text_size(px(if height() > 40. { 16. } else { 14. }))
            .value(get)
            .on_change(move |value: &str| set(value)),
    )
}

pub(in crate::shell) fn number(
    p: Palette,
    title: String,
    step: f64,
    get: impl Fn() -> f32 + 'static,
    set: impl Fn(f32) + 'static,
) -> impl IntoElement {
    let h = height();
    nsh_base::number_input()
        .accessibility_label(title)
        // Use the shortest round-tripping f32 representation.
        .value(move || get().to_string().parse::<f64>().ok())
        .step(step)
        .controls_right(true)
        .flex_row()
        .flex_1()
        .min_w(px(0.))
        .h(px(h))
        .bg(rgb(p.control))
        .rounded(px(12.))
        .focus_within(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
        .controls_style(|s| s.w(px(20.)).h_full().justify_center())
        .increment_button_style(|s| s.flex_1().items_center().justify_center())
        .increment_button(glyph(Lucide::ChevronUp, p.muted, 14.))
        .decrement_button_style(|s| s.flex_1().items_center().justify_center())
        .decrement_button(glyph(Lucide::ChevronDown, p.muted, 14.))
        .input_style(move |s| {
            s.flex_1()
                .min_w(px(0.))
                .h_full()
                .px(px(6.))
                .text_color(rgb(p.ink))
                .text_size(px(if h > 40. { 16. } else { 14. }))
        })
        .on_change(move |v: &Option<f64>| {
            if let Some(n) = v.map(|n| n as f32).filter(|n| n.is_finite()) {
                set(n);
            }
        })
}

pub(in crate::shell) fn opacity(
    p: Palette,
    title: String,
    get: impl Fn() -> f32 + 'static,
    set: impl Fn(f32) + 'static,
) -> impl IntoElement {
    nsh_base::slider()
        .min(0.)
        .max(1.)
        .step(0.01)
        .accessibility_label(title)
        .value(move || nsh_base::SliderValue::Single(get() as f64))
        .h(px(height()))
        .flex_1()
        .min_w(px(0.))
        .justify_center()
        .px(px(9.))
        .track_style(|s| s.h(px(32.)).justify_center())
        .indicator_style(move |s| s.h(px(12.)).rounded(px(6.)).bg(rgb(p.control)))
        .range_style(move |s| s.bg(rgb(p.accent)).rounded(px(6.)))
        .thumb_style(move |s| {
            s.w(px(8.))
                .h(px(32.))
                .rounded(px(4.))
                .border_2()
                .border_color(rgb(p.surface))
                .bg(rgb(p.accent))
        })
        .on_change(move |v: &nsh_base::SliderValue| set(v.start() as f32))
}

pub(super) fn vector(
    p: Palette,
    title: String,
    get: impl Fn(usize) -> f32 + Copy + 'static,
    set: impl Fn(usize, f32) + Copy + 'static,
) -> View {
    let mut axes = view().flex_row().gap(px(6.)).min_w(px(0.)).h(px(height()));
    for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
        axes = axes.child(number(
            p,
            format!("{title} {axis}"),
            0.1,
            move || get(i),
            move |v| set(i, v),
        ));
    }
    view()
        .gap(px(6.))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(label(title, p.muted, 13.).font_weight(FontWeight(550)))
                .child(label("X  /  Y  /  Z", p.muted, 12.)),
        )
        .child(axes)
}

pub(super) fn dropdown(title: String) -> nsh_base::SelectElement {
    nsh_base::select()
        .accessibility_label(title)
        .cover(false)
        .item_class("focus:bg-accent")
}

pub(in crate::shell) fn select(
    p: Palette,
    t: &'static I18n,
    title: String,
    choices: &'static [(&'static str, &'static str)],
    get: impl Fn() -> &'static str + Copy + 'static,
    set: impl Fn(&str) + 'static,
) -> View {
    let select = dropdown(title.clone())
        .items(
            choices
                .iter()
                .map(|&(id, key)| nsh_base::SelectItem::new(id, t.get(key)))
                .collect::<Vec<_>>(),
        )
        .value(move || nsh_base::SelectValue::from(get()))
        .popup_style(move |s| {
            s.bg(rgb(p.surface))
                .p(px(5.))
                .rounded(px(16.))
                .max_h(px(218.))
        })
        .item_style(move |s| {
            s.min_h(px(42.))
                .px(px(12.))
                .rounded(px(12.))
                .justify_center()
                .text_color(rgb(p.ink))
                .text_size(px(14.))
        })
        .trigger(
            p.panel(12.)
                .h(px(height()))
                .px(px(10.))
                .bg(rgb(p.control))
                .focus_within(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
                .flex_row()
                .items_center()
                .justify_between()
                .child(dynamic(move || {
                    label(
                        choices
                            .iter()
                            .find(|(v, _)| *v == get())
                            .map(|(_, key)| t.get(key))
                            .unwrap_or_default(),
                        p.ink,
                        14.,
                    )
                    .font_weight(FontWeight(550))
                    .flex_1()
                    .truncate()
                }))
                .child(glyph(Lucide::ChevronDown, p.muted, 16.)),
        )
        .on_change(move |v: &Option<SharedString>| {
            if let Some(v) = v {
                set(v);
            }
        });
    row(p, title, select)
}

pub(super) fn switch(
    p: Palette,
    name: String,
    checked: impl Fn() -> bool + Copy + 'static,
    change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let on = computed(checked);
    let rtl = nsh_core::element::layout_rtl();
    let motion = if reduce_motion() { 0. } else { 170. };
    nsh_base::switch()
        .accessibility_label(name.clone())
        .checked(move || on.get())
        .on_change(move |v: &bool| change(*v))
        .min_h(px(44.))
        .flex_row_reverse()
        .items_center()
        .gap(px(12.))
        .rounded(px(12.))
        .cursor(Cursor::Pointer)
        .focus_visible(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
        .track_style(move |s| {
            s.w(px(52.))
                .h(px(32.))
                .rounded(px(16.))
                .justify_center()
                .border_2()
                .bg(rgb(p.control))
                .border_color(rgb(p.muted))
                .checked(|s| s.bg(rgb(p.accent)).border_color(rgb(p.accent)))
                .transition_colors()
                .duration(motion)
        })
        .thumb_style(move |s| {
            s.size(px(16.))
                .mx(px(6.))
                .rounded(px(12.))
                .items_center()
                .justify_center()
                .bg(rgb(p.muted))
                .checked(|s| {
                    s.size(px(24.))
                        .ml(px(if rtl { 2. } else { 22. }))
                        .mr(px(if rtl { 22. } else { 2. }))
                        .bg(rgb(p.on_accent))
                })
                .transition_all()
                .duration(motion)
        })
        .thumb(dynamic(move || {
            on.get().then(|| glyph(Lucide::Check, p.accent, 16.))
        }))
        .child(label(name, p.ink, 14.).flex_1())
}
