//! Menjalankan isi jendela di alat uji egui, tanpa jendela. Gambarnya dibuat
//! dengan penggambar aplikasinya sendiri, di memori.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use egui::{Context, Ui, UiBuilder};
use egui_kittest::{Harness, HarnessBuilder};

/// Yang dijalankan di jendela uji. Baru ada setelah konteks egui-nya dibuat.
pub struct Held<T>(Option<T>);

impl<T> Deref for Held<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.0.as_ref().expect("dibuat sebelum bingkai pertama")
    }
}

impl<T> DerefMut for Held<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.0.as_mut().expect("dibuat sebelum bingkai pertama")
    }
}

/// Jendela uji berisi yang dibuat `create`. `frame` menyusun tiap bingkainya.
pub fn build<T: 'static>(
    builder: HarnessBuilder<Held<T>>,
    create: impl FnOnce(&Context) -> T + 'static,
    mut frame: impl FnMut(&mut T, &mut Ui) + 'static,
) -> Harness<'static, Held<T>> {
    let made = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&made);
    let builder = builder.with_context_setup(move |ctx| *slot.borrow_mut() = Some(create(ctx)));
    let run = move |ui: &mut Ui, held: &mut Held<T>| {
        if held.0.is_none() {
            held.0 = made.take();
        }
        // Alat ujinya memberi tepi di sekeliling isinya. Jendela sungguhan
        // tidak.
        let window = ui.ctx().content_rect();
        let mut whole = ui.new_child(UiBuilder::new().max_rect(window));
        whole.set_clip_rect(window);
        frame(held, &mut whole);
    };
    builder.build_ui_state(run, Held(None))
}

/// Memasang penggambar aplikasi, untuk uji yang memotret jendelanya.
#[cfg(windows)]
pub fn painted<T>(builder: HarnessBuilder<T>) -> HarnessBuilder<T> {
    builder.renderer(egui_kittest::LazyRenderer::new(painter::Painter::new))
}

#[cfg(not(windows))]
pub fn painted<T>(builder: HarnessBuilder<T>) -> HarnessBuilder<T> {
    builder
}

#[cfg(windows)]
mod painter {
    use bftx_musik_app::gpu::Gpu;
    use bftx_musik_app::theme;
    use egui::epaint::textures::TexturesDelta;
    use egui::{Context, FullOutput};
    use egui_kittest::TestRenderer;

    pub struct Painter {
        gpu: Gpu,
        /// Gambar yang dibuang sesudah bingkai terakhir digambar.
        unused: TexturesDelta,
    }

    impl Painter {
        pub fn new() -> Painter {
            let gpu = Gpu::in_memory([1, 1]).expect("Windows selalu bisa menggambar dengan prosesor");
            Painter { gpu, unused: TexturesDelta::default() }
        }
    }

    impl Drop for Painter {
        fn drop(&mut self) {
            // Semua gambarnya ikut hilang bersama penggambarnya.
            self.unused.clear();
        }
    }

    impl TestRenderer for Painter {
        fn handle_delta(&mut self, delta: &mut TexturesDelta) {
            self.gpu.free(&mut self.unused);
            self.gpu.receive(delta).expect("gambarnya diterima");
            std::mem::swap(&mut self.unused, delta);
        }

        fn render(&mut self, ctx: &Context, output: &FullOutput) -> Result<image::RgbaImage, String> {
            let scale = ctx.pixels_per_point();
            let size = ctx.content_rect().size() * scale;
            let [width, height] = [size.x.round() as u32, size.y.round() as u32];
            let shapes = ctx.tessellate(output.shapes.clone(), scale);
            let picture = self
                .gpu
                .resize([width, height])
                .and_then(|()| self.gpu.draw(scale, theme::bg(), &shapes))
                .and_then(|()| self.gpu.read())
                .map_err(|err| err.to_string())?;
            image::RgbaImage::from_raw(width, height, picture.as_raw().to_vec())
                .ok_or("ukurannya tidak cocok".to_owned())
        }
    }
}
