use super::*;

struct TabDrag(usize);

const GAP: f32 = 4.;

fn tab_width(viewport: f32, count: usize) -> f32 {
    // Fit two documents on a phone; scroll additional tabs instead of shrinking their labels.
    let slots = ((viewport + GAP) / (186. + GAP)).floor().max(2.);
    let visible = slots.min(count.max(1) as f32);
    ((viewport + GAP) / visible - GAP).floor().clamp(128., 210.)
}

pub(super) fn strip(state: Model, p: Palette, t: &'static I18n) -> impl IntoElement {
    let documents = computed(move || {
        state.with(|s| {
            s.tabs
                .iter()
                .enumerate()
                .filter(|(_, tab)| !tab.is_workspace_placeholder())
                .map(|(i, tab)| (i, tab.file_name.clone(), tab.save.is_some()))
                .collect::<Vec<_>>()
        })
    });
    let active = computed(move || state.with(|s| s.active_tab));
    let viewport = signal(0.);
    let width = computed(move || documents.with(|docs| tab_width(viewport.get(), docs.len())));
    let tabs = dynamic(move || {
        let mut list = nsh_base::tabs()
            .flex_row()
            .gap(px(GAP))
            .items_center()
            .accessibility_label(t.get("menu_file"))
            .h(px(44.));
        let mut anchors = Vec::new();
        for (i, name, save) in documents.get() {
            let selected = move || active.get() == i;
            let dirty =
                computed(move || state.with(|s| s.tabs.get(i).is_some_and(|tab| tab.dirty)));
            let anchor = element_ref();
            anchors.push((i, anchor));
            let (icon, overflow) = if save {
                (Lucide::FileText, EllipsizeMode::Middle)
            } else {
                (Lucide::Layers, EllipsizeMode::Tail)
            };
            let tab = nsh_base::tab()
                .accessibility_label(name.clone())
                .selected(selected)
                .on_press(move || state.update(|s| s.activate_tab(i)))
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .pl(px(13.))
                .pr(px(4.))
                .rounded(px(16.))
                .cursor(Cursor::Pointer)
                .focus_visible(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
                .child(dynamic(move || {
                    (width.get() >= 176.).then(|| glyph(icon, p.accent, 17.))
                }))
                .child(
                    title(name.clone(), p.ink, 14.)
                        .flex_1()
                        .min_w(px(0.))
                        .number_of_lines(1u32)
                        .text_overflow(overflow),
                )
                .child(dynamic(move || {
                    dirty.get().then(|| {
                        view()
                            .w(px(8.))
                            .h(px(8.))
                            .rounded(px(4.))
                            .bg(rgb(p.warning))
                    })
                }));
            let drag = view()
                .h_full()
                .min_w(px(0.))
                .flex_1()
                .drag_value(DragValue::new(TabDrag(i)))
                .drag_preview(
                    p.floating(18.)
                        .px(px(16.))
                        .py(px(10.))
                        .max_w(px(240.))
                        .child(title(name.clone(), p.ink, 14.).truncate()),
                )
                .tooltip(p.tooltip(name))
                .child(tab);
            let target = view()
                .element_ref(&anchor)
                .test_id(&format!("document-tab-{i}"))
                .flex_row()
                .items_center()
                .gap(px(2.))
                .flex_shrink_0()
                .w(move || Length::from(px(width.get())))
                .h(px(42.))
                .pr(px(4.))
                .rounded(move || Length::from(px(if selected() { 21. } else { 12. })))
                .bg(move || rgb(if selected() { p.surface } else { p.control }))
                .transition_colors()
                .duration(if reduce_motion() { 0. } else { 170. })
                .can_drop(move |v: &DragValue| {
                    v.downcast_ref::<TabDrag>().is_some_and(|drag| drag.0 != i)
                })
                .on_drop(move |event: &DragEvent| {
                    if let Some(TabDrag(from)) = event.value.downcast_ref() {
                        state.update(|s| s.reorder_tabs(*from, i));
                    }
                })
                .child(drag)
                .child(icon_button(
                    p,
                    Lucide::X,
                    t.get("menu_close_tab"),
                    34.,
                    false,
                    true,
                    move || state.update(|s| s.request_close_tab(i)),
                ));
            list = list.child(target);
        }
        effect(move || {
            let selected = active.get();
            if viewport.get() > 0.
                && let Some(&(_, anchor)) = anchors.iter().find(|(i, _)| *i == selected)
            {
                // Newly opened tabs have no mounted target until the next frame.
                drop(request_animation_frame(move |_| {
                    anchor.reveal(nsh_core::RevealOptions::default().animated(false));
                }));
            }
        });
        list
    });
    view()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .h(px(52.))
        .pb(px(8.))
        .flex_shrink_0()
        .child(
            scroll()
                .horizontal()
                .flex_1()
                .min_w(px(0.))
                .h(px(44.))
                .on_layout(move |b: &Bounds<Points>| viewport.set(b.size.width.0.floor()))
                .child(tabs),
        )
        .child(
            icon_button(
                p,
                Lucide::Plus,
                t.get("menu_new_level"),
                40.,
                false,
                true,
                move || state.update(EditorState::new_tab),
            )
            .test_id("new-tab"),
        )
}
