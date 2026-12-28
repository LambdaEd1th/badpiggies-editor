use super::*;
use nsh_platform_macos::{ComponentContext, Components, NativeComponent};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::NSView;
use serde_json::{Value, json};
use std::{ptr::NonNull, rc::Rc};
use wgpu::rwh::{AppKitDisplayHandle, AppKitWindowHandle};
const TAG: &str = "badpiggies/viewport";

pub(super) fn host(
    id: u64,
    tick: Signal<u64>,
    size: Signal<[f32; 2]>,
    error: Signal<Option<String>>,
    frame: impl Fn(bool) + 'static,
) -> AnyElement {
    native(TAG)
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::None)
        .prop("frame", move || {
            json!([id, tick.get(), size.get(), Palette::new(dark()).stage])
        })
        .on_native_event(move |e: &NativeEvent| match e.name.as_ref() {
            "error" => error.set(Some(e.data.as_str().unwrap_or("GPU error").to_owned())),
            "frame" => frame(e.data.as_bool().unwrap_or(false)),
            _ => {}
        })
        .into_element()
}

pub(crate) fn register(components: &Components) {
    components.register(
        TAG,
        Rc::new(|ctx| {
            Box::new(Host {
                renderer: None,
                view: NSView::new(MainThreadMarker::new().expect("Native Shell UI thread")),
                ctx,
                failed: false,
            })
        }),
    );
}

struct Host {
    renderer: Option<NativeRendererHandle>,
    view: Retained<NSView>,
    ctx: ComponentContext,
    failed: bool,
}
impl NativeComponent for Host {
    fn view(&self) -> Retained<NSView> {
        self.view.clone()
    }
    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        if name != "frame" || self.failed {
            return;
        }
        let Some((id, _, [w, h], color)) =
            value.and_then(|v| serde_json::from_value::<(u64, u64, [f32; 2], u32)>(v.clone()).ok())
        else {
            return;
        };
        if w <= 0. || h <= 0. {
            return;
        }
        let Some(shared) = VIEWS.lock().unwrap().get(&id).cloned() else {
            return;
        };
        if let Err(e) = self.paint(shared, w, h, color) {
            self.failed = true;
            self.ctx.emit("error", Value::String(e));
        }
    }
}

impl Host {
    fn paint(&mut self, shared: Shared, w: f32, h: f32, color: u32) -> Result<(), String> {
        let Some(window) = self.view.window() else {
            return Ok(());
        };
        let scale = window.backingScaleFactor() as f32;
        let [width, height] = [w, h].map(|v| (v * scale).round().max(1.) as u32);
        if self.renderer.is_none() {
            let instance = wgpu::Instance::default();
            let handle = AppKitWindowHandle::new(NonNull::from(&*self.view).cast());
            // The main-thread host retains the NSView until after the renderer drops.
            let surface = unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_window_handle: handle.into(),
                    raw_display_handle: Some(AppKitDisplayHandle::new().into()),
                })
            }
            .map_err(|e| e.to_string())?;
            self.renderer = Some(NativeRendererHandle::from_surface(
                instance, surface, width, height,
            )?);
        }
        let renderer = self.renderer.as_mut().unwrap();
        renderer.set_backdrop_color((color >> 16) as u8, (color >> 8) as u8, color as u8);
        let frame = render(renderer, &shared, w, h, width, height);
        let again = frame.needs_repaint;
        if shared.lock().unwrap().present(frame) {
            self.ctx.emit("frame", Value::Bool(again));
        }
        Ok(())
    }
}
