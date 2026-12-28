use super::*;
use crate::platform::logs;

pub(super) fn panel(state: Model, p: Palette, t: &'static I18n, workspace: Owner) -> View {
    if !logs::available() {
        return view().child(label(t.get("logs_host_only"), p.muted, 12.));
    }
    let shown = signal(logs::Snapshot::default());
    let error = signal(None::<String>);
    let apply = move |result: Result<Option<logs::Snapshot>, String>| match result {
        Ok(snapshot) => {
            error.set(None);
            if let Some(s) = snapshot
                && s.revision >= shown.with_untracked(|old| old.revision)
            {
                shown.set(s);
            }
        }
        Err(e) => error.set(Some(e)),
    };
    let panel = Owner::current();
    drop(spawn(async move {
        loop {
            let revision = shown.with_untracked(|s| s.revision);
            apply(logs::read(Some(revision)).await);
            timer(std::time::Duration::from_millis(500)).await;
        }
    }));
    let empty = computed(move || shown.with(|s| s.text.is_empty()));
    view()
        .gap(px(14.))
        .child(
            scroll()
                .h(px((window().height.0 * 0.52).clamp(148., 480.)))
                .bg(rgb(p.stage))
                .rounded(px(14.))
                .p(px(14.))
                .selectable(true)
                .child(dynamic(move || {
                    if let Some(message) = error.get() {
                        label(message, p.error, 14.)
                    } else {
                        label(shown.with(|s| s.text.clone()), p.ink, 13.)
                            .font_family("monospace")
                            .line_height(px(20.))
                    }
                })),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(px(8.))
                .child(
                    command(
                        Lucide::Trash,
                        t.get("logs_clear"),
                        (p.control, p.ink),
                        42.,
                        move || {
                            panel.run(|| {
                                drop(spawn(async move {
                                    apply(logs::clear().await.map(Some));
                                }))
                            });
                        },
                    )
                    .disabled(move || empty.get())
                    .opacity(move || if empty.get() { 0.38 } else { 1.0_f32 }),
                )
                .child(
                    command(
                        Lucide::Download,
                        t.get("menu_export_log"),
                        (p.accent, p.on_accent),
                        42.,
                        move || {
                            workspace.run(|| {
                                files::export_logs(state, shown.with_untracked(|s| s.text.clone()))
                            });
                        },
                    )
                    .disabled(move || empty.get())
                    .opacity(move || if empty.get() { 0.38 } else { 1.0_f32 }),
                ),
        )
}
