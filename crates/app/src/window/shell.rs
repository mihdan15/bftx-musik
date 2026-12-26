//! Jendela Windows: kejadian dari Windows sampai ke egui lewat winit, dan
//! hasilnya digambar lewat [`gpu`](crate::gpu).

use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::epaint::textures::TexturesDelta;
use egui::{
    Context, IconData, OutputCommand, PlatformOutput, RawInput, ViewportCommand, ViewportEvent, ViewportId,
    ViewportInfo,
};
use egui_winit::{ActionRequested, accesskit_winit};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::SystemServices::{
    HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetSystemMetrics, MSG, PM_QS_POSTMESSAGE, PM_REMOVE, PeekMessageW, SM_CXICON, SM_CXSMICON,
    WM_TIMER,
};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::platform::windows::{CornerPreference, WindowExtWindows};
use winit::window::{Icon, Window, WindowId};

use super::{Error, Frame, Options, Program};
use crate::gpu::Gpu;
use crate::{browser, cover};

/// Jarak terpendek antara dua pekerjaan selama jendelanya tidak tampil.
const HIDDEN_EVERY: Duration = Duration::from_millis(100);
/// Jendela yang tertutup jendela lain digambar paling sering sekian lama
/// sekali.
const COVERED_EVERY: Duration = Duration::from_secs(2);
/// Selama ada yang belum digambar, jendela yang tertutup diperiksa lagi
/// sesering ini. Windows tidak memberi tahu saat jendelanya tersingkap.
const LOOK_EVERY: Duration = Duration::from_millis(200);
/// Bingkai yang gagal digambar dicoba lagi sesudah selama ini.
const RETRY: Duration = Duration::from_millis(100);
/// Bingkai yang gagal berturut-turut sebelum kartu grafisnya dianggap
/// terputus.
const MOST_FAILURES: u32 = 20;

pub type Create<'a> = Box<dyn FnOnce(&Context, &Frame) -> Box<dyn Program> + 'a>;

pub fn run(options: Options, create: Create<'_>) -> Result<(), Error> {
    let events = EventLoop::with_user_event().build().map_err(|err| Error::Window(err.to_string()))?;
    // Gerakan tetikus mentah tidak dipakai. Letaknya sudah datang sendiri.
    events.listen_device_events(DeviceEvents::Never);
    let mut shell = Shell { options, create: Some(create), wake: events.create_proxy(), open: None, outcome: Ok(()) };
    events.run_app(&mut shell).map_err(|err| Error::Window(err.to_string()))?;
    shell.outcome
}

/// Yang membangunkan putaran kejadian dari luar.
enum Wake {
    /// egui minta digambar pada saat `at`. `pass` nomor bingkai saat dia
    /// memintanya.
    Repaint {
        at: Instant,
        pass: u64,
    },
    Access(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for Wake {
    fn from(event: accesskit_winit::Event) -> Wake {
        Wake::Access(event)
    }
}

struct Shell<'a> {
    options: Options,
    create: Option<Create<'a>>,
    wake: EventLoopProxy<Wake>,
    open: Option<Open>,
    outcome: Result<(), Error>,
}

/// Jendela yang sedang terbuka. Dilepas menurut urutan di sini: jendelanya
/// yang terakhir.
struct Open {
    program: Box<dyn Program>,
    state: egui_winit::State,
    gpu: Gpu,
    ctx: Context,
    info: ViewportInfo,
    started: Instant,
    /// Kapan bingkai terakhir dijalankan, dan kapan terakhir digambar.
    ran: Instant,
    drawn: Instant,
    /// Kapan bingkai berikutnya dijalankan.
    next: Option<Instant>,
    /// Kapan jendela yang tertutup diperiksa lagi. Kosong kalau semuanya sudah
    /// digambar.
    look: Option<Instant>,
    /// Masukan yang belum dibaca egui, karena jendelanya tidak digambar.
    unread: RawInput,
    /// Gambar yang belum diterima kartu grafis.
    textures: TexturesDelta,
    /// Potret, salin, dan tempel yang diminta.
    actions: Vec<ActionRequested>,
    /// Sudah ditampilkan. Bingkai pertama digambar sebelum jendelanya tampil,
    /// supaya tidak sempat kosong.
    shown: bool,
    /// Memori kartu grafisnya sudah dilepas sejak jendelanya tidak tampil.
    resting: bool,
    /// Bingkai terakhir yang gagal digambar berturut-turut.
    failures: u32,
    graphics_lost: Option<fn(String)>,
    /// Layar tempat jendelanya berada, dan lama satu bingkainya.
    screen: Option<MonitorHandle>,
    screen_frame: f32,
    frame: Frame,
    window: Window,
}

impl Shell<'_> {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<Open, Error> {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        ctx.options_mut(|options| options.max_passes = 2.try_into().expect("dua bukan nol"));
        // Huruf yang tidak ada di huruf aplikasi diambil dari Windows.
        ctx.add_font_provider(Arc::new(egui_system_font_provider::SystemFontProvider::new()));

        let mut viewport = std::mem::take(&mut self.options.viewport).with_visible(false);
        if let Some(size) = viewport.inner_size {
            // Jendela terakhir bisa lebih besar daripada layar yang sekarang.
            viewport.inner_size = Some(size.min(largest_screen(events)));
        }
        let window =
            egui_winit::create_window(&ctx, events, &viewport).map_err(|err| Error::Window(err.to_string()))?;
        self.set_icons(&window);
        // Mini player juga bersudut bulat di Windows 11, walaupun ukurannya
        // tidak bisa ditarik.
        window.set_corner_preference(CornerPreference::Round);

        let size = window.inner_size();
        let gpu = Gpu::for_window(handle_of(&window), [size.width, size.height])
            .map_err(|err| Error::Graphics(err.to_string()))?;

        let mut info = ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &ctx, &window, true);
        let scale = egui_winit::pixels_per_point(&ctx, &window);
        ctx.input_mut(|input| {
            input.raw.viewports.insert(ViewportId::ROOT, info.clone());
            input.pixels_per_point = scale;
        });
        let wake = Mutex::new(self.wake.clone());
        ctx.set_request_repaint_callback(move |asked| {
            let at = Instant::now() + asked.delay;
            let asked = Wake::Repaint { at, pass: asked.current_cumulative_pass_nr };
            if let Ok(wake) = wake.lock() {
                let _ = wake.send_event(asked);
            }
        });
        let mut state = egui_winit::State::new(
            ctx.clone(),
            ViewportId::ROOT,
            events,
            Some(window.scale_factor() as f32),
            events.system_theme(),
            Some(gpu.longest_side()),
        );
        state.init_accesskit(events, &window, self.wake.clone());

        let handle = handle_of(&window).0 as isize;
        let frame = Frame { window: handle, card: gpu.card().to_owned(), broken: Cell::new(false) };
        let create = self.create.take().expect("jendelanya hanya dibuka sekali");
        let started = Instant::now();
        let screen = window.current_monitor();
        Ok(Open {
            program: create(&ctx, &frame),
            state,
            gpu,
            ctx,
            info,
            started,
            ran: started,
            drawn: started,
            next: None,
            look: None,
            unread: RawInput::default(),
            textures: TexturesDelta::default(),
            actions: Vec::new(),
            shown: false,
            resting: false,
            failures: 0,
            graphics_lost: Some(self.options.graphics_lost),
            screen_frame: frame_of(screen.as_ref()),
            screen,
            frame,
            window,
        })
    }

    /// Ikon untuk Alt+Tab dan bilah tugas, digambar tepat seukurannya.
    fn set_icons(&self, window: &Window) {
        let icon = |metric| {
            // Aman: hanya membaca ukuran.
            let side = unsafe { GetSystemMetrics(metric) }.max(16) as usize;
            let IconData { rgba, width, height } = (self.options.icon)(side);
            Icon::from_rgba(rgba, width, height).ok()
        };
        window.set_window_icon(icon(SM_CXSMICON));
        window.set_taskbar_icon(icon(SM_CXICON));
    }

    /// Menjalankan satu bingkai sekarang juga.
    fn pass(&mut self, events: &ActiveEventLoop) {
        if let Some(open) = &mut self.open
            && open.pass(events)
        {
            self.close(events);
        }
    }

    fn close(&mut self, events: &ActiveEventLoop) {
        if let Some(mut open) = self.open.take() {
            open.program.closing();
            open.textures.clear();
        }
        events.exit();
    }

    /// Menjalankan bingkai yang sudah waktunya, lalu mengatur kapan bangun
    /// lagi.
    fn check(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        if let Some(open) = &mut self.open
            && open.look.is_some_and(|look| look <= now)
        {
            open.look = None;
            if open.draws() {
                open.next = Some(now);
            } else {
                open.look = Some(now + LOOK_EVERY);
            }
        }
        if let Some(open) = &mut self.open
            && open.next.is_some_and(|next| next <= now)
        {
            open.next = None;
            // Windows tidak mengirim permintaan gambar ke jendela yang tidak
            // tampil.
            if open.hidden() {
                self.pass(events);
            } else {
                open.window.request_redraw();
            }
        }
        let next = self.open.as_ref().and_then(|open| open.next.into_iter().chain(open.look).min());
        events.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

impl ApplicationHandler<Wake> for Shell<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.open.is_some() || self.create.is_none() {
            return;
        }
        match self.open(events) {
            Ok(open) => {
                self.open = Some(open);
                self.pass(events);
            }
            Err(err) => {
                self.outcome = Err(err);
                events.exit();
            }
        }
        self.check(events);
    }

    fn new_events(&mut self, events: &ActiveEventLoop, _cause: StartCause) {
        self.check(events);
    }

    fn user_event(&mut self, events: &ActiveEventLoop, wake: Wake) {
        let Some(open) = &mut self.open else { return };
        match wake {
            Wake::Repaint { at, pass } => {
                // Yang diminta sebelum bingkai terakhir sudah terpenuhi.
                let now = open.ctx.cumulative_pass_nr();
                if now == pass || now == pass + 1 {
                    open.ask(at);
                }
            }
            Wake::Access(event) => match event.window_event {
                accesskit_winit::WindowEvent::InitialTreeRequested => {
                    open.ctx.enable_accesskit();
                    self.pass(events);
                }
                accesskit_winit::WindowEvent::ActionRequested(request) => {
                    open.state.on_accesskit_action_request(request);
                    open.ask(Instant::now());
                }
                accesskit_winit::WindowEvent::AccessibilityDeactivated => open.ctx.disable_accesskit(),
            },
        }
        self.check(events);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _window: WindowId, event: WindowEvent) {
        let Some(open) = &mut self.open else { return };
        match event {
            WindowEvent::RedrawRequested => {
                run_due_timers();
                self.pass(events);
            }
            WindowEvent::CloseRequested => {
                open.info.events.push(ViewportEvent::Close);
                open.ask(Instant::now());
            }
            event => {
                let answer = open.state.on_window_event(&open.window, &event);
                let size = open.window.inner_size();
                if matches!(event, WindowEvent::Moved(_)) {
                    open.moved();
                }
                if matches!(event, WindowEvent::Resized(_)) && size.width > 0 && size.height > 0 {
                    // Langsung digambar, supaya isinya mengikuti tepi jendela
                    // yang sedang ditarik.
                    self.pass(events);
                } else if answer.repaint {
                    open.ask(Instant::now());
                }
            }
        }
        self.check(events);
    }
}

/// Meminta Windows mengambil lagi memori kosong yang masih dipegang program
/// ini, termasuk oleh driver kartu grafisnya.
fn tidy() {
    let wanted = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
    let size = size_of_val(&wanted);
    // Aman: keterangannya sebesar yang disebut. Tidak ada memori terpakai yang
    // berubah, dan kalau ditolak, tidak terjadi apa-apa.
    let _ = unsafe { HeapSetInformation(None, HeapOptimizeResources, Some((&raw const wanted).cast()), size) };
}

impl Open {
    /// Minta satu bingkai pada saat `at`.
    fn ask(&mut self, at: Instant) {
        let at = if self.hidden() { at.max(self.ran + HIDDEN_EVERY) } else { at };
        self.next = Some(self.next.map_or(at, |next| next.min(at)));
    }

    /// Jendelanya bisa berpindah ke layar lain.
    fn moved(&mut self) {
        let screen = self.window.current_monitor();
        if screen != self.screen {
            self.screen_frame = frame_of(screen.as_ref());
            self.screen = screen;
        }
    }

    /// Jendelanya disembunyikan atau dikecilkan ke bilah tugas. Sebelum
    /// pertama kali tampil belum dihitung, karena bingkai pertamanya harus
    /// digambar.
    fn hidden(&self) -> bool {
        self.shown && (self.window.is_visible() == Some(false) || self.window.is_minimized() == Some(true))
    }

    /// Bingkai yang dijalankan sekarang perlu digambar.
    fn draws(&self) -> bool {
        if self.hidden() {
            return false;
        }
        let covered = self.shown && !self.window.has_focus() && cover::covered(handle_of(&self.window));
        !covered || self.drawn.elapsed() >= COVERED_EVERY
    }

    /// Satu bingkai. Benar kalau jendelanya harus ditutup.
    fn pass(&mut self, events: &ActiveEventLoop) -> bool {
        egui_winit::update_viewport_info(&mut self.info, &self.ctx, &self.window, false);
        let mut newer = self.state.take_egui_input(&self.window);
        newer.time = Some(self.started.elapsed().as_secs_f64());
        newer.predicted_dt = self.screen_frame;
        newer.viewports = std::iter::once((ViewportId::ROOT, self.info.clone())).collect();
        let mut input = std::mem::take(&mut self.unread);
        input.append(newer);
        self.program.input(&self.ctx, &mut input);
        let close_asked = input.viewport().close_requested();
        self.info.events.clear();

        self.ran = Instant::now();
        let commands = if self.draws() || self.actions.iter().any(ActionRequested::wants_paint) {
            self.draw(events, input)
        } else {
            let mut commands = self.work(events, input);
            if commands.contains(&ViewportCommand::Visible(true)) {
                // Digambar sebelum tampil lagi, supaya tidak sempat kosong.
                let mut input = std::mem::take(&mut self.unread);
                input.viewports.values_mut().for_each(|info| info.events.clear());
                commands.extend(self.draw(events, input));
            }
            commands
        };
        let stays = commands.contains(&ViewportCommand::CancelClose);
        egui_winit::process_viewport_commands(&self.ctx, &mut self.info, commands, &self.window, &mut self.actions);
        close_asked && !stays
    }

    /// Menjalankan pekerjaan program tanpa menggambar.
    fn work(&mut self, events: &ActiveEventLoop, input: RawInput) -> Vec<ViewportCommand> {
        let mut output = self.ctx.run_logic(&input, |ctx| self.program.logic(ctx, &self.frame));
        self.unread = input;
        self.pass_on(events, output.platform_output);
        if !self.hidden() {
            self.look.get_or_insert_with(|| Instant::now() + LOOK_EVERY);
        } else {
            self.look = None;
            if !std::mem::replace(&mut self.resting, true) {
                // Yang dikecilkan ke bilah tugas masih punya gambar kecil di
                // sana, dan sering dibuka lagi.
                let gone = self.window.is_visible() == Some(false);
                if gone {
                    self.program.rest();
                    self.textures.append(self.ctx.tex_manager().write().take_delta());
                    self.gpu.free(&mut self.textures);
                }
                self.gpu.rest(gone);
                if gone {
                    tidy();
                }
            }
        }
        output.viewport_commands.remove(&ViewportId::ROOT).unwrap_or_default()
    }

    /// Menyusun, menggambar, dan menampilkan satu bingkai.
    fn draw(&mut self, events: &ActiveEventLoop, input: RawInput) -> Vec<ViewportCommand> {
        (self.drawn, self.look, self.resting) = (Instant::now(), None, false);
        let mut output = self.ctx.run_ui(input, |ui| {
            self.program.logic(ui.ctx(), &self.frame);
            self.program.ui(ui);
        });
        self.pass_on(events, output.platform_output);
        self.textures.append(std::mem::take(&mut output.textures_delta));

        let size = self.window.inner_size();
        if self.frame.broken.get() {
            self.lost("diputus untuk pemeriksaan".to_owned());
        } else if size.width > 0 && size.height > 0 {
            let shapes = self.ctx.tessellate(output.shapes, output.pixels_per_point);
            let background = self.program.background();
            let drawn = self
                .gpu
                .resize([size.width, size.height])
                .and_then(|()| self.gpu.receive(&mut self.textures))
                .and_then(|()| self.gpu.draw(output.pixels_per_point, background, &shapes))
                .and_then(|()| {
                    self.gpu.free(&mut self.textures);
                    self.take_pictures();
                    self.gpu.show(background)
                });
            match drawn {
                Ok(()) => self.failures = 0,
                Err(err) => self.failed(&err),
            }
        }
        if !std::mem::replace(&mut self.shown, true) {
            self.window.set_visible(true);
        }
        self.finish_clipboard();
        output.viewport_output.remove(&ViewportId::ROOT).map(|output| output.commands).unwrap_or_default()
    }

    /// Meneruskan yang diminta egui ke Windows: penunjuk tetikus, papan klip,
    /// dan halaman web. Yang terakhir tidak dikerjakan egui-winit.
    fn pass_on(&mut self, events: &ActiveEventLoop, mut output: PlatformOutput) {
        output.commands.retain(|command| match command {
            OutputCommand::OpenUrl(page) => {
                browser::open(&page.url);
                false
            }
            _ => true,
        });
        self.state.handle_platform_output_with_event_loop(&self.window, events, output);
    }

    /// Bingkainya gagal digambar. Selama kartu grafisnya tidak terputus,
    /// bingkainya dicoba lagi sebentar lagi.
    fn failed(&mut self, err: &windows::core::Error) {
        self.failures += 1;
        match self.gpu.lost() {
            Some(cause) => self.lost(cause.to_string()),
            None if self.failures >= MOST_FAILURES => self.lost(err.to_string()),
            None => self.ask(Instant::now() + RETRY),
        }
    }

    /// Kartu grafisnya terputus. Diberitahukan sekali, lalu programnya
    /// dijalankan lagi supaya bisa menyimpan dan menutup diri.
    fn lost(&mut self, detail: String) {
        self.textures.clear();
        if let Some(tell) = self.graphics_lost.take() {
            tell(detail);
        }
        self.ask(Instant::now());
    }

    /// Memotret bingkai yang baru digambar, kalau diminta.
    fn take_pictures(&mut self) {
        let (asked, rest) = std::mem::take(&mut self.actions)
            .into_iter()
            .partition(|action| matches!(action, ActionRequested::Screenshot(_)));
        self.actions = rest;
        self.actions.retain(|action| !matches!(action, ActionRequested::PaintWhileHidden));
        let asked: Vec<ActionRequested> = asked;
        if asked.is_empty() {
            return;
        }
        let Ok(picture) = self.gpu.read().map(Arc::new) else { return };
        for action in asked {
            if let ActionRequested::Screenshot(tell) = action {
                tell.complete(Arc::clone(&picture));
            }
        }
    }

    /// Meneruskan salin, potong, dan tempel yang diminta lewat menu, bukan
    /// lewat papan ketik.
    fn finish_clipboard(&mut self) {
        for action in std::mem::take(&mut self.actions) {
            let event = match action {
                ActionRequested::Cut => egui::Event::Cut,
                ActionRequested::Copy => egui::Event::Copy,
                ActionRequested::Paste => match self.state.clipboard_text() {
                    Some(text) if !text.is_empty() => egui::Event::Paste(text.replace("\r\n", "\n")),
                    _ => continue,
                },
                ActionRequested::Screenshot(_) | ActionRequested::PaintWhileHidden => continue,
            };
            self.state.egui_input_mut().events.push(event);
            self.ask(Instant::now());
        }
    }
}

fn handle_of(window: &Window) -> HWND {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => HWND(handle.hwnd.get() as *mut _),
        _ => HWND::default(),
    }
}

/// Lama satu bingkai `screen`, dalam detik.
fn frame_of(screen: Option<&MonitorHandle>) -> f32 {
    let thousandths = screen.and_then(MonitorHandle::refresh_rate_millihertz).unwrap_or(60_000);
    1000.0 / thousandths.max(1000) as f32
}

/// Ukuran layar terbesar yang terpasang, dalam titik.
fn largest_screen(events: &ActiveEventLoop) -> egui::Vec2 {
    let sizes = events.available_monitors().map(|screen| {
        let size = screen.size().to_logical::<f32>(screen.scale_factor());
        egui::vec2(size.width, size.height)
    });
    sizes.reduce(egui::Vec2::max).filter(|size| size.min_elem() > 0.0).unwrap_or(egui::Vec2::INFINITY)
}

/// Menjalankan pengatur waktu Windows yang sudah waktunya.
///
/// Luncuran gulir panel sentuh datang dari pengatur waktu semacam itu, dan
/// Windows baru menjalankannya kalau tidak ada lagi yang minta digambar.
/// Selama halamannya bergulir selalu ada yang minta digambar, jadi tanpa ini
/// luncurannya tersendat.
fn run_due_timers() {
    const MOST: usize = 16;
    let mut message = MSG::default();
    for _ in 0..MOST {
        // Aman: ini utas jendelanya, dan pesannya hanya pengatur waktu.
        unsafe {
            if !PeekMessageW(&mut message, None, WM_TIMER, WM_TIMER, PM_REMOVE | PM_QS_POSTMESSAGE).as_bool() {
                return;
            }
            DispatchMessageW(&message);
        }
    }
}
