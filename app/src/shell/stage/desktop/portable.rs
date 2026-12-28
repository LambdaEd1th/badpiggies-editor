use super::*;
use nsh_core::element::ImageSrc;
use std::cell::RefCell;

// NSH clears an image when its source changes, even for in-memory RGBA.
// Only update the back layer, and swap once its pixels are ready.
#[derive(Clone, Copy)]
struct FramePair {
    layers: [Signal<Option<ImageSrc>>; 2],
    front: Signal<usize>,
    loading: Stored<Option<usize>>,
    latest: Stored<Option<ImageSrc>>,
}

impl FramePair {
    fn new() -> Self {
        Self {
            layers: [signal(None), signal(None)],
            front: signal(0),
            loading: stored(None),
            latest: stored(None),
        }
    }

    fn submit(self, frame: ImageSrc) {
        if self.loading.get().is_some() {
            // Replacing the in-flight source could cancel every load during animation.
            self.latest.replace(Some(frame));
            return;
        }
        let back = 1 - self.front.get_untracked();
        self.loading.replace(Some(back));
        self.layers[back].set(Some(frame));
    }

    fn finish(self, index: usize, result: Result<(), &str>) {
        if self.loading.get() != Some(index) {
            return;
        }
        self.loading.replace(None);
        match result {
            Ok(()) => self.front.set(index),
            Err(message) => log::warn!("Failed to display viewport frame: {message}"),
        }
        if let Some(frame) = self.latest.replace(None) {
            self.submit(frame);
        }
    }

    fn layer(self, index: usize) -> impl IntoElement {
        let source = self.layers[index];
        when(
            move || source.with(Option::is_some),
            move || {
                image(move || source.get().expect("submitted viewport frame"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .opacity(move || {
                        if self.front.get() == index {
                            1.0_f32
                        } else {
                            0.0
                        }
                    })
                    .on_load(move |_: &Size<DevicePixels>| self.finish(index, Ok(())))
                    .on_error(move |message: &str| self.finish(index, Err(message)))
            },
        )
    }
}

// GTK and Win32 do not give an ordinary layout element its own swapchain.
// Present the same GPU frame through Native Shell's RGBA image source.
pub(super) fn host(
    shared: Shared,
    tick: Signal<u64>,
    size: Signal<[f32; 2]>,
    error: Signal<Option<String>>,
    on_frame: impl Fn(bool) + 'static,
) -> AnyElement {
    let frames = FramePair::new();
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
            frames.submit(ImageSrc::rgba(width, height, r.read_pixels()?));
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
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::None)
        .child(frames.layer(0))
        .child(frames.layer(1))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::reactive::Runtime;

    #[test]
    fn slow_load_keeps_visible_frame_and_coalesces_new_frames() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let pair = FramePair::new();
        let visible = || pair.layers[pair.front.get()].get();
        let frame = |n| ImageSrc::rgba(1, 1, vec![n, 0, 0, 255]);
        let (first, second, last) = (frame(1), frame(2), frame(4));

        pair.submit(first.clone());
        assert_eq!(visible(), None);
        pair.finish(1, Ok(()));
        pair.submit(second.clone());
        pair.submit(frame(3));
        pair.submit(last.clone());
        pair.finish(1, Ok(())); // A repeated notification for the visible image.
        assert_eq!(visible(), Some(first));
        assert_eq!(pair.layers[0].get(), Some(second.clone()));

        pair.finish(0, Ok(()));
        assert_eq!(visible(), Some(second));
        assert_eq!(pair.layers[1].get(), Some(last.clone()));
        pair.finish(1, Ok(()));
        assert_eq!(visible(), Some(last));
        assert_eq!(pair.loading.get(), None);
    }

    #[test]
    fn failed_frame_does_not_clear_or_stall_the_viewport() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let pair = FramePair::new();
        let first = ImageSrc::rgba(1, 1, vec![0; 4]);
        let resized = ImageSrc::rgba(2, 1, vec![255; 8]);
        pair.submit(first.clone());
        pair.finish(1, Ok(()));
        pair.submit(ImageSrc::rgba(1, 1, vec![128; 4]));
        pair.submit(resized.clone());
        pair.finish(0, Err("load failed"));
        assert_eq!(pair.layers[pair.front.get()].get(), Some(first));
        pair.finish(0, Ok(()));
        assert_eq!(pair.layers[pair.front.get()].get(), Some(resized));
    }
}
