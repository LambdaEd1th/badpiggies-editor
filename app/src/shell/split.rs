use super::*;
use crate::platform::preferences;

pub(super) fn group(horizontal: bool) -> nsh_base::ResizablePanelGroupElement {
    let group = if horizontal {
        nsh_base::h_resizable()
    } else {
        nsh_base::v_resizable()
    };
    group
        .gap(px(10.))
        .handle_thumb_class(
            "h-[32px] w-[4px] rounded-full bg-muted-foreground opacity-30 group-hover:opacity-70 group-active:opacity-100 group-focus-visible:opacity-100",
        )
}

pub(super) fn sidebar(
    index: usize,
    visible: impl Fn() -> bool + Copy + 'static,
    content: impl IntoElement,
) -> nsh_base::ResizablePanelElement {
    let (min, max, compact, normal) = match index {
        0 => (200., 480., 230., 260.),
        _ => (260., 560., 300., 330.),
    };
    let saved = preferences::panel_width(index);
    nsh_base::resizable_panel()
        .size_range(px(min)..px(max))
        .size(move || {
            let default = if window().width.0 < 1180. {
                compact
            } else {
                normal
            };
            Some(px(saved.unwrap_or(default)))
        })
        .visible(visible)
        .on_resize(move |width: &Points| preferences::set_panel_width(index, width.0))
        .child(content)
}
