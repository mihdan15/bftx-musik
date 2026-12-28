//! Jendela Windows: kejadian dari Windows sampai ke egui lewat winit, dan
//! hasilnya digambar lewat [`gpu`](crate::gpu).
//!
//! Selama programnya memakai [`Panel`], jendela besarnya disembunyikan dan
//! semuanya lewat jendela panelnya. Bagi egui keduanya jendela yang sama.

use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::epaint::textures::TexturesDelta;
use egui::{
    Color32, Context, Event, IconData, OutputCommand, PlatformOutput, RawInput, ViewportCommand, ViewportEvent,
    ViewportId, ViewportInfo,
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

use super::aside::{self, Lookout};
use super::{Error, Frame, Options, Panel, Program, panel};
use crate::gpu::{Gpu, Surface};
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
/// Panel yang menyingkir selama ini melepas gambar-gambarnya. Yang menyingkir
/// sebentar langsung utuh waktu kembali.
const REST_AFTER: Duration = Duration::from_secs(10);
/// Jendela yang baru dipakai sering baru memenuhi layar sesaat kemudian, jadi
/// layarnya diperiksa sekali lagi sesudah selama ini.
const LOOK_AGAIN: Duration = Duration::from_millis(300);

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
    /// Jendela aplikasi lain berganti atau sedang diseret.
    Around,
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

/// Yang sedang terbuka. Dilepas menurut urutan di sini: jendelanya sesudah
/// penggambarnya.
struct Open {
    program: Box<dyn Program>,
    gpu: Gpu,
    ctx: Context,
    /// Jendela yang sedang dipakai: jendela besarnya, atau panelnya.
    face: Face,
    /// Yang hanya ada selama panelnya dipakai.
    folded: Option<Folded>,
    /// Panel yang baru ditutup, dengan tempat gambarnya. Baru dilepas sesudah
    /// kejadian yang sedang berjalan selesai, karena bisa berasal dari jendela
    /// itu sendiri.
    leftover: Option<(Surface, Face)>,
    wake: EventLoopProxy<Wake>,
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
    /// Memori kartu grafisnya sudah dilepas sejak jendelanya tidak tampil.
    resting: bool,
    /// Bingkai terakhir yang gagal digambar berturut-turut.
    failures: u32,
    graphics_lost: Option<fn(String)>,
    /// Layar tempat jendelanya berada, dan lama satu bingkainya.
    screen: Option<MonitorHandle>,
    screen_frame: f32,
    frame: Frame,
}

/// Satu jendela dengan penerjemah kejadiannya. Dilepas menurut urutan di sini:
/// jendelanya yang terakhir.
struct Face {
    state: egui_winit::State,
    info: ViewportInfo,
    /// Sudah ditampilkan. Bingkai pertama digambar sebelum jendelanya tampil,
    /// supaya tidak sempat kosong.
    shown: bool,
    window: Window,
}

struct Folded {
    /// Jendela besar yang disembunyikan, dan tempat gambarnya.
    surface: Surface,
    big: Face,
    /// Bagian panelnya yang menerima klik.
    clip: panel::Clip,
    lookout: Lookout,
    /// Kapan layarnya diperiksa lagi. Kosong selama panelnya disembunyikan
    /// programnya sendiri.
    watch: Option<Instant>,
    /// Sejak kapan panelnya tidak tampil.
    tucked: Option<Instant>,
}

impl Face {
    /// `window` belum pernah tampil.
    fn new(
        events: &ActiveEventLoop,
        ctx: &Context,
        window: Window,
        wake: EventLoopProxy<Wake>,
        longest_side: usize,
    ) -> Face {
        let mut info = ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, ctx, &window, true);
        let mut state = egui_winit::State::new(
            ctx.clone(),
            ViewportId::ROOT,
            events,
            Some(window.scale_factor() as f32),
            events.system_theme(),
            Some(longest_side),
        );
        state.init_accesskit(events, &window, wake);
        Face { state, info, shown: false, window }
    }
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

        let face = Face::new(events, &ctx, window, self.wake.clone(), gpu.longest_side());
        let scale = egui_winit::pixels_per_point(&ctx, &face.window);
        ctx.input_mut(|input| {
            input.raw.viewports.insert(ViewportId::ROOT, face.info.clone());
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

        let frame = Frame {
            window: handle_of(&face.window).0 as isize,
            card: gpu.card().to_owned(),
            broken: Cell::new(false),
            aside: Cell::new(false),
        };
        let create = self.create.take().expect("jendelanya hanya dibuka sekali");
        let started = Instant::now();
        let screen = face.window.current_monitor();
        Ok(Open {
            program: create(&ctx, &frame),
            gpu,
            ctx,
            face,
            folded: None,
            leftover: None,
            wake: self.wake.clone(),
            started,
            ran: started,
            drawn: started,
            next: None,
            look: None,
            unread: RawInput::default(),
            textures: TexturesDelta::default(),
            actions: Vec::new(),
            resting: false,
            failures: 0,
            graphics_lost: Some(self.options.graphics_lost),
            screen_frame: frame_of(screen.as_ref()),
            screen,
            frame,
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
            && open.folded.as_ref().is_some_and(|folded| folded.watch.is_some_and(|watch| watch <= now))
        {
            open.look_around(aside::EVERY);
        }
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
                open.face.window.request_redraw();
            }
        }
        let next = self.open.as_ref().and_then(|open| {
            let watch = open.folded.as_ref().and_then(|folded| folded.watch);
            [open.next, open.look, watch].into_iter().flatten().min()
        });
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
                accesskit_winit::WindowEvent::ActionRequested(request) if event.window_id == open.face.window.id() => {
                    open.face.state.on_accesskit_action_request(request);
                    open.ask(Instant::now());
                }
                accesskit_winit::WindowEvent::ActionRequested(_) => {}
                accesskit_winit::WindowEvent::AccessibilityDeactivated => open.ctx.disable_accesskit(),
            },
            Wake::Around => open.look_around(LOOK_AGAIN),
        }
        self.check(events);
    }

    fn about_to_wait(&mut self, _events: &ActiveEventLoop) {
        if let Some(open) = &mut self.open {
            open.leftover = None;
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        let Some(open) = &mut self.open else { return };
        match event {
            WindowEvent::CloseRequested => {
                open.face.info.events.push(ViewportEvent::Close);
                open.ask(Instant::now());
            }
            event if window != open.face.window.id() => {
                // Jendela besar yang disembunyikan tetap mencatat kejadiannya,
                // misalnya fokus yang hilang. Panel yang sudah ditutup tidak.
                if let Some(Folded { big, .. }) = &mut open.folded
                    && big.window.id() == window
                {
                    let _ = big.state.on_window_event(&big.window, &event);
                }
            }
            WindowEvent::RedrawRequested => {
                run_due_timers();
                self.pass(events);
            }
            event => {
                let answer = open.face.state.on_window_event(&open.face.window, &event);
                let size = open.face.window.inner_size();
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
        let screen = self.face.window.current_monitor();
        if screen != self.screen {
            self.screen_frame = frame_of(screen.as_ref());
            self.screen = screen;
        }
    }

    /// Jendelanya disembunyikan atau dikecilkan ke bilah tugas. Sebelum
    /// pertama kali tampil belum dihitung, karena bingkai pertamanya harus
    /// digambar.
    fn hidden(&self) -> bool {
        let Face { shown, window, .. } = &self.face;
        *shown && (window.is_visible() == Some(false) || window.is_minimized() == Some(true))
    }

    /// Bingkai yang dijalankan sekarang perlu digambar.
    fn draws(&self) -> bool {
        if self.hidden() {
            return false;
        }
        let Face { shown, window, .. } = &self.face;
        // Panelnya selalu di depan.
        let covered = self.folded.is_none() && *shown && !window.has_focus() && cover::covered(handle_of(window));
        !covered || self.drawn.elapsed() >= COVERED_EVERY
    }

    /// Satu bingkai. Benar kalau jendelanya harus ditutup.
    fn pass(&mut self, events: &ActiveEventLoop) -> bool {
        let mut input = self.input();
        self.program.input(&self.ctx, &mut input);
        let close_asked = input.viewport().close_requested();
        self.face.info.events.clear();

        self.ran = Instant::now();
        let commands = if self.draws() || self.actions.iter().any(ActionRequested::wants_paint) {
            self.draw(events, input)
        } else {
            let mut commands = self.work(events, input);
            if self.returns(&commands) {
                // Digambar sebelum tampil lagi, supaya tidak sempat kosong.
                let mut input = std::mem::take(&mut self.unread);
                input.viewports.values_mut().for_each(|info| info.events.clear());
                commands.extend(self.draw(events, input));
            }
            commands
        };
        let stays = commands.contains(&ViewportCommand::CancelClose);
        self.follow_panel(events);
        self.obey(commands);
        close_asked && !stays
    }

    /// Masukan sejak bingkai terakhir, bersama yang belum dibaca egui.
    fn input(&mut self) -> RawInput {
        let Face { state, info, window, .. } = &mut self.face;
        egui_winit::update_viewport_info(info, &self.ctx, window, false);
        let mut newer = state.take_egui_input(window);
        newer.time = Some(self.started.elapsed().as_secs_f64());
        newer.predicted_dt = self.screen_frame;
        newer.viewports = std::iter::once((ViewportId::ROOT, info.clone())).collect();
        let mut input = std::mem::take(&mut self.unread);
        input.append(newer);
        input
    }

    /// Jendela yang sedang tidak tampil akan tampil lagi sesudah bingkai ini.
    fn returns(&self, commands: &[ViewportCommand]) -> bool {
        match (self.program.panel(), &self.folded) {
            (None, None) => commands.contains(&ViewportCommand::Visible(true)),
            (Some(panel), Some(_)) => panel.area.is_some(),
            // Jendelanya berganti, lihat [`Open::follow_panel`].
            _ => false,
        }
    }

    /// Mengerjakan perintah egui untuk jendelanya. Letak panel dan tampil
    /// tidaknya hanya menurut [`Program::panel`].
    fn obey(&mut self, mut commands: Vec<ViewportCommand>) {
        if let Some(Folded { big, .. }) = &self.folded {
            commands.retain(|command| match command {
                ViewportCommand::Title(title) => {
                    big.window.set_title(title);
                    false
                }
                ViewportCommand::Close | ViewportCommand::Screenshot(_) => true,
                _ => false,
            });
        }
        let Face { info, window, .. } = &mut self.face;
        egui_winit::process_viewport_commands(&self.ctx, info, commands, window, &mut self.actions);
    }

    /// Membuka, menutup, atau memindahkan panelnya menurut programnya.
    fn follow_panel(&mut self, events: &ActiveEventLoop) {
        match (self.program.panel(), self.folded.is_some()) {
            (Some(panel), false) => {
                if let Err(why) = self.fold(events, &panel) {
                    self.program.without_panel(why);
                    self.ask(Instant::now());
                }
            }
            (None, true) => self.unfold(events),
            (Some(panel), true) => self.place_panel(&panel),
            (None, false) => {}
        }
    }

    /// Membuka `panel` dan menyembunyikan jendela besarnya.
    fn fold(&mut self, events: &ActiveEventLoop, panel: &Panel) -> Result<(), String> {
        let title = self.face.window.title();
        let window = panel::create(events, &title, panel).map_err(|err| err.to_string())?;
        let handle = handle_of(&window);
        let surface = self.gpu.see_through(handle, [1, 1]).map_err(|err| err.to_string())?;
        let mut clip = None;
        panel::place(handle, panel, egui_winit::pixels_per_point(&self.ctx, &window), &mut clip);

        let small = Face::new(events, &self.ctx, window, self.wake.clone(), self.gpu.longest_side());
        let (big, surface) = (std::mem::replace(&mut self.face, small), self.gpu.turn_to(surface));
        let wake = self.wake.clone();
        let lookout = Lookout::new(move || {
            let _ = wake.send_event(Wake::Around);
        });
        self.folded = Some(Folded { surface, big, clip, lookout, watch: None, tucked: None });
        // Digambar sebelum tampil, dan jendela besarnya baru hilang sesudah itu.
        self.turned();
        self.look_around(LOOK_AGAIN);
        self.face.shown = true;
        self.draw_now(events);
        if let Some(panel) = self.program.panel() {
            self.place_panel(&panel);
        }
        if let Some(Folded { big, surface, .. }) = &mut self.folded {
            big.window.set_visible(false);
            self.gpu.empty(surface);
        }
        Ok(())
    }

    /// Menutup panelnya dan menampilkan jendela besarnya lagi.
    fn unfold(&mut self, events: &ActiveEventLoop) {
        let Some(Folded { surface, big, .. }) = self.folded.take() else { return };
        let small = std::mem::replace(&mut self.face, big);
        let surface = self.gpu.turn_to(surface);
        self.turned();
        self.frame.aside.set(false);
        // Digambar sebelum tampil, dan panelnya baru hilang sesudah itu.
        self.face.shown = false;
        self.draw_now(events);
        self.face.window.focus_window();
        panel::show(handle_of(&small.window), false);
        self.leftover = Some((surface, small));
    }

    /// Jendela yang dipakai baru saja berganti. Penunjuk dan tombol yang tadi
    /// ditekan tertinggal di jendela sebelumnya.
    fn turned(&mut self) {
        self.unread = RawInput::default();
        self.face.state.egui_input_mut().events.extend([Event::PointerGone, Event::WindowFocused(false)]);
        (self.look, self.resting) = (None, false);
        self.moved();
    }

    /// Satu bingkai yang langsung digambar, juga selama jendelanya belum
    /// tampil.
    fn draw_now(&mut self, events: &ActiveEventLoop) {
        let input = self.input();
        self.face.info.events.clear();
        let commands = self.draw(events, input);
        self.obey(commands);
    }

    /// Memasang letak dan bentuk panelnya, dan menampilkan atau
    /// menyembunyikannya.
    fn place_panel(&mut self, panel: &Panel) {
        let Some(folded) = &mut self.folded else { return };
        let window = &self.face.window;
        let handle = handle_of(window);
        panel::place(handle, panel, egui_winit::pixels_per_point(&self.ctx, window), &mut folded.clip);
        let now = Instant::now();
        let shown = panel.area.is_some();
        // Selama menyingkir, layarnya terus diperiksa supaya bisa kembali.
        folded.watch = if shown || self.frame.aside.get() { folded.watch.or(Some(now + aside::EVERY)) } else { None };
        if window.is_visible() != Some(shown) {
            panel::show(handle, shown);
            folded.tucked = (!shown).then_some(now);
            if !shown {
                self.ask(now + REST_AFTER);
            }
        }
    }

    /// Memeriksa perlu tidaknya panelnya menyingkir, lalu mengatur
    /// pemeriksaan berikutnya. Letaknya ikut dibetulkan kalau susunan layarnya
    /// berubah.
    fn look_around(&mut self, next: Duration) {
        let (Some(folded), Some(panel)) = (&mut self.folded, self.program.panel()) else { return };
        if panel.area.is_none() && !self.frame.aside.get() {
            folded.watch = None;
            return;
        }
        let window = &self.face.window;
        let handle = handle_of(window);
        panel::place(handle, &panel, egui_winit::pixels_per_point(&self.ctx, window), &mut folded.clip);
        let now = Instant::now();
        let aside = folded.lookout.aside(handle, panel::middle(handle));
        folded.watch = Some(now + next);
        if self.frame.aside.replace(aside) != aside {
            self.ask(now);
        }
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
            let long = |tucked: Option<Instant>| tucked.is_some_and(|since| since.elapsed() >= REST_AFTER);
            let rests = self.folded.as_ref().is_none_or(|folded| long(folded.tucked));
            if rests && !std::mem::replace(&mut self.resting, true) {
                // Yang dikecilkan ke bilah tugas masih punya gambar kecil di
                // sana, dan sering dibuka lagi.
                let gone = self.face.window.is_visible() == Some(false);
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

        let size = self.face.window.inner_size();
        if self.frame.broken.get() {
            self.lost("diputus untuk pemeriksaan".to_owned());
        } else if size.width > 0 && size.height > 0 {
            let shapes = self.ctx.tessellate(output.shapes, output.pixels_per_point);
            let background = if self.folded.is_some() { Color32::TRANSPARENT } else { self.program.background() };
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
        if !std::mem::replace(&mut self.face.shown, true) {
            self.face.window.set_visible(true);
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
        let Face { state, window, .. } = &mut self.face;
        state.handle_platform_output_with_event_loop(window, events, output);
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
                ActionRequested::Cut => Event::Cut,
                ActionRequested::Copy => Event::Copy,
                ActionRequested::Paste => match self.face.state.clipboard_text() {
                    Some(text) if !text.is_empty() => Event::Paste(text.replace("\r\n", "\n")),
                    _ => continue,
                },
                ActionRequested::Screenshot(_) | ActionRequested::PaintWhileHidden => continue,
            };
            self.face.state.egui_input_mut().events.push(event);
            self.ask(Instant::now());
        }
    }
}

pub(super) fn handle_of(window: &Window) -> HWND {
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
