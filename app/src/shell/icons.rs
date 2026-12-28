use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::prelude::*;

fn bitmap(bytes: &[u8]) -> SharedString {
    format!("data:image/png;base64,{}", STANDARD.encode(bytes)).into()
}

pub(super) fn workshop() -> SharedString {
    static ART: std::sync::LazyLock<SharedString> =
        std::sync::LazyLock::new(|| bitmap(include_bytes!("../../assets/ui/workshop.png")));
    ART.clone()
}

pub(super) fn logo() -> SharedString {
    static LOGO: std::sync::LazyLock<SharedString> =
        std::sync::LazyLock::new(|| bitmap(include_bytes!("../../assets/ui/app-icon.png")));
    LOGO.clone()
}

pub(super) fn forward_chevron() -> nsh_icon_lucide::Icon {
    if nsh_core::element::layout_rtl() {
        nsh_icon_lucide::Lucide::ChevronLeft
    } else {
        nsh_icon_lucide::Lucide::ChevronRight
    }
}

pub(super) fn glyph(icon: nsh_icon_lucide::Icon, color: u32, size: f32) -> Svg {
    nsh_icon_lucide::icon(icon)
        .text_color(rgb(color))
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
}
