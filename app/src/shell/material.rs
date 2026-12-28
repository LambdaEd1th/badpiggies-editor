use super::*;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub dark: bool,
    pub bg: u32,
    pub surface: u32,
    pub stage: u32,
    pub control: u32,
    pub border: u32,
    pub ink: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub active: u32,
    pub on_active: u32,
    pub secondary: u32,
    pub on_secondary: u32,
    pub tertiary: u32,
    pub on_tertiary: u32,
    pub error: u32,
    pub on_error: u32,
    pub warning: u32,
}

impl Palette {
    pub const fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: 0x101612,
                surface: 0x1a231e,
                stage: 0x141a16,
                control: 0x29352d,
                border: 0x536158,
                ink: 0xe6eee6,
                muted: 0xb4c4b9,
                accent: 0x93dfb9,
                on_accent: 0x003823,
                active: 0x19513d,
                on_active: 0xb4f5d4,
                secondary: 0x394e1a,
                on_secondary: 0xd4f699,
                tertiary: 0x4a3c64,
                on_tertiary: 0xecdeff,
                error: 0xffb4ab,
                on_error: 0x690005,
                warning: 0xffb68e,
            }
        } else {
            Self {
                dark,
                bg: 0xeaf1eb,
                surface: 0xffffff,
                stage: 0xf7faf6,
                control: 0xe4ede6,
                border: 0xb9c9bf,
                ink: 0x17261f,
                muted: 0x506258,
                accent: 0x006947,
                on_accent: 0xffffff,
                active: 0xb4f2d1,
                on_active: 0x064630,
                secondary: 0xd9f69e,
                on_secondary: 0x2a4312,
                tertiary: 0xe9deff,
                on_tertiary: 0x483665,
                error: 0xb3261e,
                on_error: 0xffffff,
                warning: 0xa44314,
            }
        }
    }

    pub fn install() {
        let pair = |role: fn(Self) -> u32| {
            AdaptiveColor::rgb(role(Self::new(false)), role(Self::new(true)))
        };
        let mut theme = nsh_base::Theme::default();
        theme.background = pair(|p| p.bg);
        theme.foreground = pair(|p| p.ink);
        theme.card = pair(|p| p.surface);
        theme.card_foreground = theme.foreground;
        theme.popover = theme.card;
        theme.popover_foreground = theme.foreground;
        theme.primary = pair(|p| p.accent);
        theme.primary_foreground = pair(|p| p.on_accent);
        theme.secondary = pair(|p| p.secondary);
        theme.secondary_foreground = pair(|p| p.on_secondary);
        theme.muted = pair(|p| p.control);
        theme.muted_foreground = pair(|p| p.muted);
        theme.set_color("syntax-comment", theme.muted_foreground);
        theme.accent = pair(|p| p.active);
        theme.accent_foreground = pair(|p| p.on_active);
        theme.border = pair(|p| p.border);
        theme.input = theme.border;
        theme.ring = theme.primary;
        theme.destructive = pair(|p| p.error);
        theme.sidebar = theme.card;
        theme.sidebar_foreground = theme.foreground;
        theme.sidebar_primary = theme.primary;
        theme.sidebar_primary_foreground = theme.primary_foreground;
        theme.sidebar_accent = theme.accent;
        theme.sidebar_accent_foreground = theme.accent_foreground;
        theme.sidebar_border = theme.border;
        theme.sidebar_ring = theme.ring;
        set_tokens(theme);
    }

    pub fn panel(self, radius: f32) -> View {
        view()
            .bg(rgb(self.surface))
            .rounded(px(radius))
            .min_w(px(0.))
            .min_h(px(0.))
    }

    pub fn subtle_border(self) -> Rgba {
        rgba((self.border << 8) | 0x85)
    }

    pub fn floating(self, radius: f32) -> View {
        self.panel(radius).shadow([
            shadow(3., 9., if self.dark { 0x0000004d } else { 0x06281722 }),
            shadow(1., 3., if self.dark { 0x0000004d } else { 0x06281718 }),
        ])
    }

    pub fn side_panel(self) -> View {
        self.panel(20.).overflow_hidden()
    }

    pub fn scrim(self) -> Rgba {
        rgba(if self.dark { 0x0308059e } else { 0x0c211965 })
    }

    pub fn tooltip(self, title: String) -> AnyElement {
        view()
            .rounded(px(8.))
            .px(px(12.))
            .py(px(7.))
            .bg(rgb(self.ink))
            .child(label(title, self.surface, 13.))
            .into_element()
    }
}

fn shadow(y: f32, blur: f32, color: u32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        color: rgba(color).into(),
        ..Default::default()
    }
}

pub(super) fn label(value: impl Into<SharedString>, color: u32, size: f32) -> Text {
    text(value.into())
        .text_color(rgb(color))
        .text_size(px(size))
        .min_w(px(0.))
}

pub(super) fn title(value: impl Into<SharedString>, color: u32, size: f32) -> Text {
    label(value, color, size).font_weight(FontWeight(650))
}

pub(super) fn action(label: String, f: impl Fn() + 'static) -> nsh_base::ButtonElement {
    nsh_base::button()
        .accessibility_label(label)
        .cursor(Cursor::Pointer)
        .items_center()
        .justify_center()
        .transition_all()
        .duration(if reduce_motion() { 0. } else { 160. })
        .focus_visible(|s| {
            s.ring(px(2.))
                .ring_color(AdaptiveColor::rgb(0x006947, 0x93dfb9))
        })
        .active(|s| s.scale(0.96).rounded(px(10.)))
        .on_press(f)
}

pub(super) fn icon_button(
    p: Palette,
    icon: Icon,
    name: String,
    size: f32,
    active: bool,
    enabled: bool,
    f: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    let ink = if active { p.on_active } else { p.ink };
    action(name.clone(), f)
        .disabled(!enabled)
        .selected(active)
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .rounded(px(if active { 13. } else { size / 2. }))
        .bg(if active { rgb(p.active) } else { rgba(0) })
        .hover(|s| s.bg(rgb(if active { p.active } else { p.control })))
        .opacity(if enabled { 1. } else { 0.38 })
        .child(
            view()
                .size_full()
                .items_center()
                .justify_center()
                .tooltip(p.tooltip(name))
                .child(glyph(icon, ink, if size >= 40. { 21. } else { 18. })),
        )
}

pub(super) fn pill(p: Palette, name: String, f: impl Fn() + 'static) -> nsh_base::ButtonElement {
    action(name.clone(), f)
        .px(px(16.))
        .h(px(38.))
        .rounded(px(19.))
        .bg(rgb(p.control))
        .hover(|s| s.bg(rgb(p.active)))
        .child(title(name, p.ink, 14.))
}

pub(super) fn command(
    icon: Icon,
    name: String,
    colors: (u32, u32),
    height: f32,
    f: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    let (background, foreground) = colors;
    action(name.clone(), f)
        .flex_row()
        .gap(px(9.))
        .px(px(if height >= 48. { 24. } else { 16. }))
        .h(px(height))
        .rounded(px(height / 2.))
        .bg(rgb(background))
        .hover(|s| s.opacity(0.9))
        .child(glyph(
            icon,
            foreground,
            if height >= 48. { 22. } else { 18. },
        ))
        .child(title(name, foreground, if height >= 48. { 16. } else { 14. }).truncate())
}

pub(super) fn check_mark(p: Palette, checked: bool) -> View {
    let box_view = view()
        .w(px(20.))
        .h(px(20.))
        .rounded(px(6.))
        .border_2()
        .border_color(rgb(if checked { p.accent } else { p.muted }))
        .items_center()
        .justify_center();
    if checked {
        box_view
            .bg(rgb(p.accent))
            .child(glyph(Lucide::Check, p.on_accent, 16.))
    } else {
        box_view
    }
}
