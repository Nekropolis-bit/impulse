//! A `Canvas` made of the SDK's overlay.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    mem,
    sync::{
        Arc,
        mpsc::{Sender, channel},
    },
    time::Instant,
};

use anyhow::{Context, Result, anyhow};
use futures::{
    FutureExt, StreamExt,
    channel::{
        mpsc::{UnboundedSender, unbounded},
        oneshot,
    },
    future::{self, BoxFuture},
};
use model::{
    Camera, Canvas, CanvasEvent, Cursor, Failure, FailureKind, Layers, Rect, Scene, Sight, Surface, Texture, World, WorldAim,
    WorldDistance, WorldMark,
};
use overlay_sdk::{Aim, Distance, Dll, Error, Event, Fence, InputEvent, Layer, Mark, Overlay, Shared, Sprite, Start};
use parking_lot::Mutex;

/// Blocking. `load` brings the DLL into the game, once the game is ours alone.
pub fn inside(pid: u32, dll: &str, load: impl FnOnce() -> Result<()> + Send + 'static) -> Result<Canvas> {
    let (events, seen) = unbounded();
    let (answer, loaded) = channel();
    let open = Open::default();
    let load = {
        let answer = answer.clone();
        move || {
            let result = load();
            let done = result.is_ok();
            let _ = answer.send(result);
            done.then_some(()).ok_or("the DLL did not load")
        }
    };
    let overlay =
        Overlay::inside(pid, Dll::by(dll, load), teller(pid, events, answer, open.clone())).context("start the overlay's thread")?;
    loaded.recv().context("the overlay's thread ended")??;
    Ok(Canvas { layers: Box::new(Shown { overlay, layers: RefCell::default(), open }), events: seen.boxed() })
}

/// Where the world open now hears of its camera and of the pixel it asked for last.
#[derive(Default)]
struct Ears {
    sights: Option<UnboundedSender<Sight>>,
    asked: Option<([u32; 2], oneshot::Sender<Surface>)>,
}

type Open = Arc<Mutex<Ears>>;

/// The first GPU, which GPUI draws on.
const OURS: u64 = 0;

/// Of the GPU with this LUID, for the log.
fn name(luid: u64) -> String {
    // SAFETY: a plain query.
    let desc = overlay_gpu::adapter(luid).and_then(|gpu| Ok(unsafe { gpu.GetDesc() }?));
    desc.map_or_else(|_| "an unknown GPU".into(), |desc| String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_owned())
}

/// Its own end ends `events`; one before the DLL loaded is the `answer`.
fn teller(pid: u32, events: UnboundedSender<CanvasEvent>, answer: Sender<Result<()>>, open: Open) -> impl FnMut(Event) + Send + 'static {
    let (started, mut ready, mut gpu) = (Instant::now(), false, 0);
    move |event| {
        let tell = |event| drop(events.unbounded_send(event));
        match event {
            Event::Frame { size: (width, height), adapter } => {
                if mem::replace(&mut gpu, adapter) != adapter {
                    let ours = overlay_gpu::adapter(OURS).and_then(|gpu| overlay_gpu::id_of(&gpu));
                    if ours.is_ok_and(|ours| ours != adapter) {
                        log::warn!("overlay: the game in process {pid} draws on {}, Impulse on {}", name(adapter), name(OURS));
                        return tell(CanvasEvent::OtherGpu);
                    }
                    log::info!("overlay: the game in process {pid} draws on {}, as Impulse does", name(adapter));
                }
                if !mem::replace(&mut ready, true) {
                    log::debug!("overlay: ours in process {pid} is ready in {} ms", started.elapsed().as_millis());
                    tell(CanvasEvent::Ready);
                }
                tell(CanvasEvent::Resized { width, height });
            }
            Event::Input { layer, event: InputEvent { message, wparam, lparam }, .. } => {
                tell(CanvasEvent::Input { layer: layer as u32, message, wparam: wparam as usize, lparam: lparam as isize });
            }
            Event::Closed(Err(error)) => {
                log::warn!("overlay: ours in process {pid} ended: {error}");
                let kind = if error == Error::Gone { FailureKind::GameExited } else { FailureKind::Refused };
                let _ = answer.send(Err(anyhow!(error).context(Failure::new(kind))));
            }
            Event::Sight(sight) => {
                if let Some(sights) = &open.lock().sights {
                    let _ = sights.unbounded_send(seen(sight));
                }
            }
            Event::Picked { at, pick } => {
                if let Some((_, asked)) = open.lock().asked.take_if(|(asked, _)| *asked == at) {
                    let _ = asked.send(picked(pick));
                }
            }
            Event::Interactive(_) | Event::Closed(Ok(())) => {}
        }
    }
}

struct Shown {
    overlay: Overlay,
    /// A higher one lies in front.
    layers: RefCell<BTreeMap<u32, Layer>>,
    open: Open,
}

impl Shown {
    fn with(&self, layer: u32, act: impl FnOnce(&Layer)) {
        act(self.layers.borrow_mut().entry(layer).or_insert_with(|| {
            let layer = self.overlay.layer(layer as i32);
            layer.input(false);
            layer
        }));
    }
}

impl Layers for Shown {
    fn show(&self, layer: u32, Rect { x, y, .. }: Rect, Texture { handle, width, height, ready, .. }: Texture) {
        let ready = ready.map(|model::Fence { handle, value }| Fence { handle, value });
        let texture = overlay_sdk::Texture { shared: Shared { handle, width, height }, ready };
        self.with(layer, |layer| layer.show([x, y], texture));
    }

    fn hide(&self, layer: u32) {
        if let Some(layer) = self.layers.borrow().get(&layer) {
            layer.hide();
        }
    }

    fn interact(&self, layer: u32, on: bool) {
        self.with(layer, |layer| layer.input(on));
    }

    fn block(&self, on: bool) {
        self.overlay.interactive(on);
    }

    fn hide_button(&self, button: u8) {
        self.overlay.hide_button(button);
    }

    fn cursor(&self, layer: u32, cursor: Cursor) {
        self.with(layer, |layer| layer.cursor(shape(cursor)));
    }

    fn world(&self, known: &[String], now: bool) -> Result<World, Failure> {
        let (tell, sights) = unbounded();
        *self.open.lock() = Ears { sights: Some(tell), asked: None };
        let world = opened(&self.overlay, known, now).map_err(Failure::from)?;
        Ok(World { scene: Box::new(Seen { world, over: None, open: Some(self.open.clone()) }), sights: sights.boxed() })
    }
}

fn opened(overlay: &Overlay, known: &[String], now: bool) -> Result<overlay_sdk::World> {
    // A way another build wrote may read as none.
    let known = known.iter().filter_map(|path| path.parse().ok()).collect();
    overlay.world(known, if now { Start::Now } else { Start::InPlay }).context("open the game's world")
}

/// `sights` end with the window.
pub fn over(pid: u32, known: &[String], now: bool) -> Result<World> {
    let (tell, sights) = unbounded();
    let heard = move |event| match event {
        Event::Sight(sight) => drop(tell.unbounded_send(seen(sight))),
        Event::Closed(Err(error)) => log::warn!("overlay: ours over process {pid} ended: {error}"),
        _ => {}
    };
    let overlay = Overlay::over(pid, heard).context("start the overlay's thread")?;
    let world = opened(&overlay, known, now)?;
    Ok(World { scene: Box::new(Seen { world, over: Some(overlay), open: None }), sights: sights.boxed() })
}

struct Seen {
    world: overlay_sdk::World,
    // Its window lasts as long.
    over: Option<Overlay>,
    // `None` over the game, where nobody has its depth.
    open: Option<Open>,
}

impl Scene for Seen {
    fn atlas(&self, size: (u32, u32), bgra: Vec<u8>) {
        self.world.atlas(size, bgra);
    }

    fn show(&self, marks: Vec<WorldMark>) {
        let mark = |WorldMark { at, sprite, slack }| Mark { at, sprite: cut(sprite), slack, ..Mark::default() };
        self.world.marks(marks.into_iter().map(mark).collect::<Vec<_>>());
    }

    fn aim(&self, aimed: Option<WorldAim>) {
        let told = |WorldDistance { ends, digits, from, scale }| Distance { ends: ends.map(cut), digits: digits.map(cut), from, scale };
        let aim = |WorldAim { at, edge, line, middle, distance, reach }| Aim {
            at,
            edge: cut(edge),
            line: cut(line),
            middle: cut(middle),
            distance: distance.map(told),
            reach,
        };
        self.world.aim(aimed.map(aim));
    }

    fn camera(&self) -> Option<Camera> {
        self.world.view().map(|overlay_sdk::View { at, forward, right, up, near, .. }| Camera { at, forward, right, up, near })
    }

    fn projection(&self) -> Option<model::Projection> {
        let view = self.world.view()?;
        let distance = view.near.max(1.) * 100.;
        let ahead = [0, 1, 2].map(|i| view.at[i] + view.forward[i] * distance);
        let right = [0, 1, 2].map(|i| ahead[i] + view.right[i] * distance);
        let focal = (view.pixel(right)?[0] - view.pixel(ahead)?[0]).abs();
        Some(model::Projection { focal, pixel: Box::new(move |at| view.pixel(at)) })
    }

    fn frame(&self) -> Option<(u32, u32)> {
        self.world.frame()
    }

    fn pick(&self, at: [u32; 2]) -> BoxFuture<'static, Surface> {
        let Some(open) = &self.open else { return future::ready(Surface::Unsupported).boxed() };
        let (tell, told) = oneshot::channel();
        open.lock().asked = Some((at, tell));
        self.world.pick(at);
        told.map(|told| told.unwrap_or(Surface::Nothing)).boxed()
    }

    fn hide_from_capture(&self, on: bool) {
        if let Some(over) = &self.over {
            over.hide_from_capture(on);
        }
    }
}

fn cut(model::Sprite { corner, size, anchor }: model::Sprite) -> Sprite {
    Sprite { corner, size, anchor }
}

fn seen(sight: overlay_sdk::Sight) -> Sight {
    use overlay_sdk::Sight as Told;
    match sight {
        Told::Turn => Sight::Turn,
        Told::Found => Sight::Found,
        Told::Paths(paths) => Sight::Paths(paths.iter().map(ToString::to_string).collect()),
        Told::Lost => Sight::Lost,
        Told::Unfound => Sight::Unfound,
        Told::Markless => Sight::Markless,
    }
}

fn picked(pick: overlay_sdk::Pick) -> Surface {
    use overlay_sdk::Pick as Told;
    match pick {
        Told::Point(at) => Surface::Point(at),
        Told::Sky => Surface::Nothing,
        Told::Missed(why) => {
            log::debug!("overlay: no point under the pixel: {why}");
            Surface::Nothing
        }
        Told::Unsupported => Surface::Unsupported,
    }
}

fn shape(cursor: Cursor) -> overlay_sdk::Cursor {
    use overlay_sdk::Cursor as Shape;
    match cursor {
        Cursor::Arrow => Shape::Arrow,
        Cursor::Text => Shape::Text,
        Cursor::Cross => Shape::Cross,
        Cursor::Hand => Shape::Hand,
        Cursor::ResizeLeftRight => Shape::ResizeLeftRight,
        Cursor::ResizeUpDown => Shape::ResizeUpDown,
        Cursor::ResizeFalling => Shape::ResizeFalling,
        Cursor::ResizeRising => Shape::ResizeRising,
        Cursor::NotAllowed => Shape::NotAllowed,
    }
}

#[cfg(test)]
#[test]
fn a_game_on_another_gpu_never_gets_ready() {
    let ours = overlay_gpu::adapter(OURS).and_then(|gpu| overlay_gpu::id_of(&gpu)).expect("a GPU");
    let heard = |adapter| {
        let ((events, seen), (answer, _loaded)) = (unbounded(), channel());
        let mut tell = teller(1, events, answer, Open::default());
        tell(Event::Frame { size: (8, 4), adapter });
        drop(tell);
        futures::executor::block_on(seen.collect::<Vec<_>>())
    };
    assert_eq!(heard(ours ^ 1), [CanvasEvent::OtherGpu]);
    assert_eq!(heard(ours), [CanvasEvent::Ready, CanvasEvent::Resized { width: 8, height: 4 }]);
}

#[cfg(test)]
#[test]
fn an_answer_goes_to_the_question_about_its_pixel() {
    let ((events, _seen), (answer, _loaded)) = (unbounded(), channel());
    let (asked, mut told) = oneshot::channel();
    let open = Arc::new(Mutex::new(Ears { sights: None, asked: Some(([4, 2], asked)) }));
    let mut tell = teller(1, events, answer, open);
    tell(Event::Picked { at: [0, 0], pick: overlay_sdk::Pick::Sky });
    assert_eq!(told.try_recv(), Ok(None));
    tell(Event::Picked { at: [4, 2], pick: overlay_sdk::Pick::Point([1., 2., 3.]) });
    assert_eq!(told.try_recv(), Ok(Some(Surface::Point([1., 2., 3.]))));
}
