use super::*;
use crate::platform::processing;
use badpiggies_editor_core::worker_protocol::{TextMatch, WorkerRequest, WorkerResponse};
use nsh_base::{
    Editor, EditorApi, EditorCommand, EditorPosition, EditorSearch, EditorSearchResult,
    EditorSelection,
};

fn position(xml: &str, offset: usize) -> EditorPosition {
    let before = &xml[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or("")
        .encode_utf16()
        .count();
    EditorPosition::new(line as u32, column as u32)
}

pub(super) fn editor(
    state: Model,
    p: Palette,
    t: &'static I18n,
    owner: Owner,
    open: Signal<bool>,
) -> View {
    let control = component_ref::<Editor>();
    let xml = computed(move || {
        state.with(|s| {
            s.active()
                .save
                .as_ref()
                .map(|d| d.xml.clone())
                .unwrap_or_default()
        })
    });
    let query = signal(String::new());
    let replacement = signal(String::new());
    let sensitive = signal(false);
    let native_result = signal(EditorSearchResult::default());
    // NSH replaces all hits, but caps the navigation list at 10,000.
    let worker = computed(move || native_result.with(|v| v.count >= 10_000));
    let select_first = signal(false);
    let matches = signal(Vec::<TextMatch>::new());
    let current = signal(0usize);
    let generation = signal(0u64);
    let interactive = computed(move || {
        state.with(|s| s.modal.is_none() && s.menu_open.is_none() && s.mobile_panel.is_none())
    });
    effect(move || {
        if !interactive.get() {
            return;
        }
        let options = KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        };
        on_key_with("mod+f", options, move |_| open.set(true));
        if open.get() {
            on_key_with("escape", options, move |_| {
                open.set(false);
                if let Some(api) = control.api::<EditorApi>() {
                    api.focus();
                }
            });
        }
    });
    effect(move || {
        let revision = generation.get_untracked().wrapping_add(1);
        generation.set(revision);
        matches.set(vec![]);
        current.set(0);
        if !open.get() || !worker.get() {
            return;
        }
        let query = query.get();
        if query.is_empty() {
            return;
        }
        let text = xml.get();
        let case_sensitive = sensitive.get();
        drop(spawn(async move {
            let reply = processing::perform(WorkerRequest::SearchText {
                text,
                query,
                case_sensitive,
            })
            .await;
            if generation.get_untracked() == revision {
                match reply {
                    Ok(WorkerResponse::TextMatches { matches: found }) => {
                        if let Some(hit) = found.first()
                            && let Some(api) = control.api::<EditorApi>()
                        {
                            xml.with_untracked(|v| {
                                api.set_selections(vec![EditorSelection::new(
                                    position(v, hit.start),
                                    position(v, hit.end),
                                )])
                            });
                        }
                        matches.set(found);
                    }
                    Err(error) => state.update(|s| s.active_mut().status = error),
                    _ => {}
                }
            }
        }));
    });
    let show = move |step: i32| {
        if !worker.get_untracked() {
            if let Some(api) = control.api::<EditorApi>() {
                api.run(if step > 0 {
                    EditorCommand::FindNext
                } else {
                    EditorCommand::FindPrevious
                });
            }
            return;
        }
        let selected = matches.with_untracked(|hits| {
            if hits.is_empty() {
                return None;
            }
            let n = (current.get_untracked() as i64 + step as i64).rem_euclid(hits.len() as i64)
                as usize;
            current.set(n);
            Some(hits[n])
        });
        if let Some(hit) = selected
            && let Some(api) = control.api::<EditorApi>()
        {
            xml.with_untracked(|v| {
                api.set_selections(vec![EditorSelection::new(
                    position(v, hit.start),
                    position(v, hit.end),
                )])
            });
        }
    };
    let replace = move |all: bool| {
        let Some(api) = control.api::<EditorApi>() else {
            return;
        };
        let text = replacement.get_untracked();
        if all {
            api.replace_all(text);
        } else if worker.get_untracked() {
            let hit = matches.with_untracked(|hits| hits.get(current.get_untracked()).copied());
            if let Some(hit) = hit {
                xml.with_untracked(|xml| {
                    api.set_selections(vec![EditorSelection::new(
                        position(xml, hit.start),
                        position(xml, hit.end),
                    )]);
                });
                api.insert(text);
            }
        } else {
            if native_result.with_untracked(|r| r.current.is_none()) {
                api.run(EditorCommand::FindNext);
            }
            api.replace(text);
        }
    };
    view()
        .flex_1()
        .rounded(px(16.))
        .overflow_hidden()
        .min_w(px(0.))
        .min_h(px(0.))
        .child(dynamic(move || {
            if !open.get() {
                return None;
            }
            let field = |name: &str| {
                nsh_base::input()
                    .label(t.get(name))
                    .placeholder(t.get(name))
                    .flex_1()
                    .min_w(px(0.))
                    .h(px(40.))
                    .px(px(12.))
                    .rounded(px(14.))
                    .bg(rgb(p.control))
                    .text_color(rgb(p.ink))
                    .text_size(px(14.))
                    .focus_within(move |s| s.ring(px(2.)).ring_color(rgb(p.accent)))
            };
            let find = field("text_find")
                .auto_focus(true)
                .value(move || query.get())
                .on_change(move |v: &str| {
                    select_first.set(true);
                    query.set(v.into());
                })
                .on_key_down(move |e: &KeyEvent| {
                    if e.key.eq_ignore_ascii_case("enter") {
                        show(if e.modifiers.shift { -1 } else { 1 });
                    }
                });
            let with = field("text_replace")
                .value(move || replacement.get())
                .on_change(move |v: &str| replacement.set(v.into()))
                .on_key_down(move |e: &KeyEvent| {
                    if e.key.eq_ignore_ascii_case("enter") {
                        replace(false);
                    }
                });
            let count = dynamic(move || {
                let (index, total) = if worker.get() && !matches.with(Vec::is_empty) {
                    (current.get() + 1, matches.with(Vec::len))
                } else {
                    native_result
                        .with(|r| (r.current.map_or(0, |i| i as usize + 1), r.count as usize))
                };
                title(format!("{index}/{total}"), p.muted, 12.)
            });
            let button =
                |icon, key, f: Box<dyn Fn()>| icon_button(p, icon, t.get(key), 36., false, true, f);
            let row = || view().flex_row().items_center().gap(px(4.));
            Some(
                view()
                    .bg(rgb(p.surface))
                    .p(px(8.))
                    .gap(px(6.))
                    .flex_shrink_0()
                    .child(
                        row()
                            .child(find)
                            .child(count)
                            .child(button(
                                Lucide::ChevronUp,
                                "text_previous",
                                Box::new(move || show(-1)),
                            ))
                            .child(button(
                                Lucide::ChevronDown,
                                "text_next",
                                Box::new(move || show(1)),
                            ))
                            .child(button(
                                Lucide::X,
                                "text_close_search",
                                Box::new(move || open.set(false)),
                            )),
                    )
                    .child(
                        row()
                            .child(with)
                            .child(dynamic(move || {
                                icon_button(
                                    p,
                                    Lucide::CaseSensitive,
                                    t.get("text_case_sensitive"),
                                    36.,
                                    sensitive.get(),
                                    true,
                                    move || {
                                        select_first.set(true);
                                        sensitive.update(|v| *v = !*v)
                                    },
                                )
                            }))
                            .child(button(
                                Lucide::Replace,
                                "text_replace",
                                Box::new(move || replace(false)),
                            ))
                            .child(button(
                                Lucide::ReplaceAll,
                                "text_replace_all",
                                Box::new(move || replace(true)),
                            )),
                    ),
            )
        }))
        .child(
            nsh_base::editor()
                .component_ref(&control)
                .language("xml")
                .search(move || {
                    (open.get() && !query.with(String::is_empty)).then(|| {
                        let mut search = EditorSearch::new(query.get());
                        search.case_sensitive = sensitive.get();
                        search
                    })
                })
                .on_search_change(move |result: &EditorSearchResult| {
                    native_result.set(result.clone());
                    if select_first.get_untracked() && result.count > 0 {
                        select_first.set(false);
                        if result.current.is_none() && result.count < 10_000 {
                            nsh_core::element::after_render(move || {
                                if let Some(api) = control.api::<EditorApi>() {
                                    api.run(EditorCommand::FindNext);
                                }
                            });
                        }
                    }
                })
                .accessibility_label(t.get("text_editor_input"))
                .value(move || SharedString::from(xml.get()))
                .auto_close(false)
                .font_size(px(14.))
                .line_height(px(22.))
                .flex_1()
                .min_h(px(0.))
                .bg(rgb(p.surface))
                .text_color(rgb(p.ink))
                .on_change(move |v: &SharedString| {
                    if !xml.with_untracked(|old| old == v.as_str()) {
                        owner.run(|| files::update_save_xml(state, v.to_string()));
                    }
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_offsets_select_utf16_columns() {
        let xml = "A\n🌱木木";
        assert_eq!(position(xml, 6), EditorPosition::new(1, 2));
        assert_eq!(position(xml, 9), EditorPosition::new(1, 3));
    }
}
