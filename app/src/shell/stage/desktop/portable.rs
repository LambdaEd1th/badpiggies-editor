use super::*;
use nsh_core::element::ImageSrc;
use std::cell::RefCell;

// GTK and Win32 do not give an ordinary layout element its own swapchain.
// Present the same GPU frame through Native Shell's RGBA image source.
pub(super) fn host(
    shared: Shared,
    tick: Signal<u64>,
    size: Signal<[f32; 2]>,
    error: Signal<Option<String>>,
    on_frame: impl Fn(bool) + 'static,
) -> AnyElement {
    let image_src = signal(ImageSrc::rgba(1, 1, vec![0u8; 4]));
    let renderer = RefCell::new(None::<NativeRendererHandle>);
    effect(move || {
        tick.get();
        let [w, h] = size.get();
        let bg = Palette::new(dark()).stage;
        if w <= 0. || h <= 0. || error.with_untracked(Option::is_some) {
            return;
        }
        let [width, height] = [w, h].map(|n| n.round().max(1.) as u32);
        let paint = || -> Result<(), String> {
            let mut slot = renderer.borrow_mut();
            if slot.is_none() {
                *slot = Some(NativeRendererHandle::offscreen(width, height)?);
            }
            let r = slot.as_mut().unwrap();
            r.set_backdrop_color((bg >> 16) as u8, (bg >> 8) as u8, bg as u8);
            let frame = render(r, &shared, w, h, width, height);
            image_src.set(ImageSrc::rgba(width, height, r.read_pixels()?));
            let again = frame.needs_repaint;
            if shared.lock().unwrap().present(frame) {
                on_frame(again);
            }
            Ok(())
        };
        if let Err(e) = untracked(paint) {
            error.set(Some(e));
        }
    });
    image(move || image_src.get())
        .absolute()
        .inset_0()
        .size_full()
        .pointer_events(PointerEvents::None)
        .into_element()
}
