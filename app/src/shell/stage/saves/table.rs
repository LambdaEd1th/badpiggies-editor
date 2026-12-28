use super::*;
use std::rc::Rc;

const SELECTOR: f32 = 46.;
const ROW: f32 = 46.;

fn check(
    p: Palette,
    title: String,
    checked: impl Fn() -> bool + Copy + 'static,
    change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    nsh_base::checkbox()
        .w(px(40.))
        .h(px(40.))
        .rounded(px(20.))
        .items_center()
        .justify_center()
        .cursor(Cursor::Pointer)
        .focus_visible(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
        .accessibility_label(title)
        .checked(checked)
        .on_change(move |value: &bool| change(*value))
        .child(dynamic(move || check_mark(p, checked())))
}

fn distribute(kind: Kind, viewport: f32, fixed: &[Option<f32>]) -> Vec<f32> {
    let base: &[f32] = match kind {
        Kind::Progress => &[72., 120., 100.],
        Kind::Achievements => &[168., 106., 116., 106.],
        Kind::Contraption => &[72., 72., 146., 148., 128., 104.],
    };
    let weight = |i: usize| {
        if kind == Kind::Progress && i > 0 {
            2.
        } else {
            1.
        }
    };
    let mut extra = viewport - SELECTOR;
    let mut units: f32 = 0.;
    for (i, &width) in base.iter().enumerate() {
        extra -= fixed[i].unwrap_or(width);
        if fixed[i].is_none() {
            units += weight(i);
        }
    }
    let unit = extra.max(0.) / units.max(1.);
    base.iter()
        .enumerate()
        .map(|(i, width)| fixed[i].unwrap_or(width + weight(i) * unit))
        .collect()
}

#[derive(Clone, Copy)]
struct Grid {
    state: Model,
    rows: Memo<Rc<[usize]>>,
    editing: Signal<Option<usize>>,
    widths: Memo<Vec<f32>>,
    fixed: Signal<Vec<Option<f32>>>,
    kind: Kind,
    p: Palette,
    t: &'static I18n,
}

impl Grid {
    fn header(self) -> impl IntoElement {
        let Self {
            state,
            rows,
            widths,
            fixed,
            kind,
            p,
            t,
            ..
        } = self;
        let all = move || {
            let Some(shown) = rows.try_get() else {
                return false;
            };
            !shown.is_empty()
                && state.with(|s| {
                    s.active()
                        .save
                        .as_ref()
                        .is_some_and(|d| shown.iter().all(|i| d.selected.contains(i)))
                })
        };
        let select = move |yes| {
            let shown = rows.get_untracked();
            state.update(|s| {
                if let Some(d) = &mut s.active_mut().save {
                    if yes {
                        d.selected.extend(shown.iter().copied());
                    } else {
                        for i in shown.iter() {
                            d.selected.remove(i);
                        }
                    }
                }
            });
        };
        let mut row = nsh_base::table_row()
            .h(px(44.))
            .items_center()
            .bg(rgb(p.control))
            .child(
                nsh_base::table_head()
                    .w(px(SELECTOR))
                    .items_center()
                    .child(check(p, t.get("menu_select_all"), all, select)),
            );
        for (i, &key) in kind.columns().iter().enumerate() {
            let start = signal(0.);
            let resize = move |dx: &Points| {
                fixed.update(|v| {
                    v[i] = Some((start.get_untracked() + dx.0).round().clamp(62., 1200.))
                });
            };
            row = row.child(
                nsh_base::table_head()
                    .w(move || Length::from(px(widths.with(|v| v[i]))))
                    .relative()
                    .h_full()
                    .px(px(12.))
                    .justify_center()
                    .child(title(column_title(key, t), p.muted, 13.).truncate())
                    .child(
                        nsh_base::resize_handle()
                            .edge(nsh_base::HandleEdge::Trailing)
                            .on_drag_start(move || start.set(widths.with_untracked(|v| v[i])))
                            .on_drag_move(resize)
                            .on_drag_end(resize)
                            .child(view().w(px(1.)).h(px(18.)).bg(rgb(p.border))),
                    ),
            );
        }
        nsh_base::table_header().flex_shrink_0().child(row)
    }

    fn row(self, row: usize) -> impl IntoElement {
        let Self {
            state,
            rows,
            editing,
            widths,
            kind,
            p,
            t,
            ..
        } = self;
        let index = move || rows.try_get()?.get(row).copied();
        let selected = move || {
            state.with(|s| {
                s.active()
                    .save
                    .as_ref()
                    .is_some_and(|d| index().is_some_and(|i| d.selected.contains(&i)))
            })
        };
        let toggle = move |_| {
            if let Some(i) = index() {
                state.update(|s| s.set_save_selection(i, true));
            }
        };
        let mut line = nsh_base::table_row()
            .h(px(ROW))
            .items_center()
            .bg(move || if selected() { rgb(p.active) } else { rgba(0) })
            .border_b_1()
            .border_color(p.subtle_border())
            .child(
                nsh_base::table_cell()
                    .w(px(SELECTOR))
                    .items_center()
                    .child(check(
                        p,
                        format!("{} {}", t.get("save_view_table"), row + 1),
                        selected,
                        toggle,
                    )),
            );
        for (col, &key) in kind.columns().iter().enumerate() {
            let name = column_title(key, t);
            let value = move || {
                state.with(|s| {
                    s.active()
                        .save
                        .as_ref()
                        .and_then(|d| cell(d.data.as_ref()?, index()?, col))
                        .unwrap_or_default()
                })
            };
            let edit = move |v: &str| {
                if let Some(i) = index() {
                    state.update(|s| s.mutate_save(|d| write_cell(d, i, col, v)));
                }
            };
            let field = nsh_base::table_cell()
                .w(move || Length::from(px(widths.with(|v| v[col]))))
                .px(px(4.))
                .justify_center();
            line = line.child(if kind.is_flag(col) {
                field.child(check(
                    p,
                    name,
                    move || value() == "true",
                    move |v| edit(if v { "true" } else { "false" }),
                ))
            } else {
                field.child(
                    nsh_base::input()
                        .label(name)
                        .value(value)
                        .on_focus(move || editing.set(index()))
                        .on_blur(move || editing.set(None))
                        .on_change(edit)
                        .min_w(px(0.))
                        .h(px(38.))
                        .px(px(8.))
                        .rounded(px(10.))
                        .hover(move |s| s.bg(rgb(p.control)))
                        .focus_within(move |s| {
                            s.ring(px(2.)).ring_color(rgb(p.accent)).bg(rgb(p.surface))
                        })
                        .text_color(rgb(p.ink))
                        .text_size(px(14.)),
                )
            });
        }
        line
    }
}

// DataTable reserves its body for scrolling and selection. Table + List
// let the actual fields receive pointer, text-selection and focus events.
pub(super) fn grid(state: Model, p: Palette, t: &'static I18n, kind: Kind) -> View {
    // A cell whose text stops matching the filter stays in its row until blur.
    let editing = signal(None);
    let rows = computed(move || {
        state.with(|s| {
            s.active()
                .save
                .as_ref()
                .map(|doc| doc.visible_rows(editing.get()).collect::<Rc<[usize]>>())
                .unwrap_or_default()
        })
    });
    let viewport = signal(0.);
    let fixed = signal(vec![None; kind.columns().len()]);
    let widths = computed(move || fixed.with(|f| distribute(kind, viewport.get(), f)));
    let grid = Grid {
        state,
        rows,
        editing,
        widths,
        fixed,
        kind,
        p,
        t,
    };
    let body = nsh_core::element::list(
        move || rows.with(|r| r.len()),
        move |at| dynamic(move || grid.row(at.index())),
    )
    .estimated_item_size(px(ROW))
    .size_full();
    let table = nsh_base::table()
        .accessibility_label(t.get("save_view_table"))
        .h_full()
        .w(move || Length::from(px(SELECTOR + widths.with(|v| v.iter().sum::<f32>()))))
        .child(grid.header())
        .child(nsh_base::table_body().flex_1().min_h(px(0.)).child(body));
    p.panel(16.)
        .flex_1()
        .overflow_hidden()
        .on_layout(move |b: &Bounds<Points>| viewport.set(b.size.width.0.floor()))
        .child(scroll().horizontal().size_full().child(table))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn columns_fill_the_available_width_without_squeezing_user_resizes() {
        let widths = distribute(Kind::Progress, 720., &[Some(140.), None, None]);
        assert_eq!(widths[0], 140.);
        assert_eq!(SELECTOR + widths.iter().sum::<f32>(), 720.);
        let narrow = distribute(Kind::Contraption, 320., &[None; 6]);
        assert!(narrow.iter().all(|w| *w >= 62.));
        assert!(narrow.iter().sum::<f32>() > 320.);
    }
}
