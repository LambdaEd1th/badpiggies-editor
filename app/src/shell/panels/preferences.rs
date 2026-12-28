use super::*;
use crate::dialog_content::*;

fn section(p: Palette, icon: Icon, name: String) -> View {
    view().gap(px(10.)).child(
        view()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .child(glyph(icon, p.accent, 19.))
            .child(title(name, p.accent, 15.)),
    )
}

fn setting_action(
    p: Palette,
    icon: Icon,
    name: String,
    run: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    action(name.clone(), run)
        .flex_row()
        .gap(px(12.))
        .px(px(16.))
        .min_h(px(50.))
        .py(px(9.))
        .rounded(px(16.))
        .bg(rgb(p.control))
        .hover(|s| s.bg(rgb(p.active)))
        .child(glyph(icon, p.ink, 20.))
        .child(title(name, p.ink, 15.).flex_1().min_w(px(0.)))
        .child(glyph(icons::forward_chevron(), p.muted, 18.))
}

pub(super) fn settings(state: Model, p: Palette, t: &'static I18n) -> View {
    let compact = window().width.0 <= 560.;
    let mut themes = nsh_base::radio_group()
        .axis(nsh_core::geometry::Axis::Horizontal)
        .accessibility_label(t.get("settings_appearance"))
        .flex_row()
        .gap(px(3.));
    for (index, opt) in ThemePreference::ALL.into_iter().enumerate() {
        let icon = match opt {
            ThemePreference::System => Lucide::Monitor,
            ThemePreference::Dark => Lucide::Moon,
            ThemePreference::Light => Lucide::Sun,
        };
        let name = t.get(&format!("theme_{}", opt.code()));
        let active = move || state.with(|s| s.theme == opt);
        let segment = nsh_base::radio()
            .accessibility_label(name.clone())
            .checked(active)
            .on_change(move |_: &bool| {
                state.update(|s| {
                    s.theme = opt;
                    if let Err(e) = crate::platform::preferences::save_theme_preference(opt) {
                        s.active_mut().status = e;
                    }
                })
            })
            .flex_1()
            .min_w(px(0.))
            .flex_row()
            .items_center()
            .justify_center()
            .min_h(px(if compact { 74. } else { 54. }))
            .py(px(9.))
            .px(px(4.))
            .rounded(px(6.))
            .rounded_l(px(if index == 0 { 25. } else { 6. }))
            .rounded_r(px(if index == 2 { 25. } else { 6. }))
            .bg(rgb(p.control))
            .gap(px(6.))
            .cursor(Cursor::Pointer)
            .checked_style(move |s| s.rounded(px(24.)).bg(rgb(p.accent)))
            .focus_visible(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
            .hover(|s| s.opacity(0.9))
            .active(|s| s.rounded(px(12.)))
            .transition_all()
            .duration(if reduce_motion() { 0. } else { 200. })
            .child(dynamic(move || {
                glyph(icon, if active() { p.on_accent } else { p.ink }, 20.)
            }))
            .child(dynamic(move || {
                title(
                    name.clone(),
                    if active() { p.on_accent } else { p.ink },
                    if compact { 13. } else { 14. },
                )
                .text_center()
            }));
        themes = themes.child(if compact { segment.flex_col() } else { segment });
    }
    let language = state.with_untracked(|s| s.language);
    let language_select = nsh_base::select()
        .accessibility_label(t.get("settings_language"))
        .items(
            Language::all()
                .iter()
                .map(|l| {
                    nsh_base::SelectItem::new(l.locale().as_str().to_owned(), l.display_name())
                })
                .collect::<Vec<_>>(),
        )
        .value(language.locale().as_str().to_owned())
        .cover(false)
        .popup_style(move |s| {
            s.bg(rgb(p.surface))
                .p(px(6.))
                .rounded(px(12.))
                .max_h(px(250.))
        })
        .item_style(|s| s.p(px(12.)).rounded(px(10.)))
        .render_item(move |e: &nsh_base::SelectEntry| label(e.title.clone(), p.ink, 15.))
        .trigger(
            view()
                .rounded(px(16.))
                .bg(rgb(p.control))
                .h(px(50.))
                .px(px(13.))
                .flex_row()
                .items_center()
                .justify_between()
                .child(title(language.display_name(), p.ink, 15.))
                .child(glyph(Lucide::ChevronDown, p.muted, 18.)),
        )
        .on_change(move |v: &Option<SharedString>| {
            if let Some(lang) = Language::all()
                .iter()
                .find(|l| Some(l.locale().as_str()) == v.as_deref())
            {
                state.update(|s| {
                    s.language = *lang;
                    if let Err(error) =
                        crate::platform::preferences::save_language_preference(*lang)
                    {
                        s.active_mut().status = error;
                    }
                });
            }
        });
    let mut about = view().gap(px(12.)).px(px(4.));
    for (key, value) in [
        ("about_version", concat!("v", env!("CARGO_PKG_VERSION"))),
        ("about_license_label", env!("CARGO_PKG_LICENSE")),
        ("about_author", AUTHOR_NAME),
    ] {
        let row = view()
            .flex_row()
            .gap(px(8.))
            .items_center()
            .child(label(t.get(key), p.muted, 14.).flex_1());
        about = about.child(if key == "about_author" {
            row.child(
                action(value.into(), || drop(open_url(AUTHOR_URL)))
                    .child(title(value, p.accent, 14.)),
            )
        } else {
            row.child(title(value, p.ink, 14.))
        });
    }
    view()
        .gap(px(23.))
        .child(section(p, Lucide::Monitor, t.get("settings_appearance")).child(themes))
        .child(section(p, Lucide::Languages, t.get("settings_language")).child(language_select))
        .child(setting_action(
            p,
            Lucide::ScrollText,
            t.get("settings_logs_open"),
            move || state.update(|s| s.modal = Some(Modal::Logs)),
        ))
        .child(
            section(p, Lucide::Info, t.get("settings_about"))
                .child(about)
                .child(setting_action(
                    p,
                    Lucide::ExternalLink,
                    t.get("about_github"),
                    || drop(open_url(GITHUB_URL)),
                )),
        )
}

pub(super) fn shortcuts(p: Palette, t: &'static I18n) -> View {
    let mut content = view().gap(px(18.));
    for (title, specs) in [
        ("shortcuts_section_keyboard", EDITING_SHORTCUTS),
        ("shortcuts_section_tools", TOOL_SHORTCUTS),
        ("menu_view", VIEW_SHORTCUTS),
    ] {
        let mut section = view().gap(px(2.)).child(
            label(t.get(title), p.accent, 15.)
                .font_weight(FontWeight(750))
                .mb(px(5.)),
        );
        for spec in specs {
            let mut row = view()
                .min_h(px(40.))
                .flex_row()
                .gap(px(4.))
                .items_center()
                .child(label(t.get(spec.label_key), p.ink, 14.).flex_1());
            for (i, key) in spec.keys.iter().enumerate() {
                if i > 0 {
                    row = row.child(label("+", p.muted, 10.));
                }
                row = row.child(
                    p.panel(6.)
                        .min_w(px(24.))
                        .h(px(26.))
                        .px(px(5.))
                        .items_center()
                        .justify_center()
                        .bg(rgb(p.tertiary))
                        .child(label(*key, p.on_tertiary, 13.)),
                );
            }
            section = section.child(row);
        }
        content = content.child(section);
    }
    content
}
