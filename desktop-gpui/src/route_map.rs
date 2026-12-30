//! Native flat route map and interactive globe using the existing offline atlas.
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{Arc, OnceLock},
    time::Duration,
};

use gpui::{prelude::*, *};
use serde::Deserialize;

use crate::design::{self, Button, Locale, Palette};

fn bundled_atlas() -> Result<Arc<Atlas>, String> {
    static ATLAS: OnceLock<Result<Arc<Atlas>, String>> = OnceLock::new();
    ATLAS
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../windows/web/atlas.json"))
                .map(|mut atlas: Atlas| {
                    atlas.index_bounds();
                    Arc::new(atlas)
                })
                .map_err(|error| error.to_string())
        })
        .clone()
}

type Coordinate = [f32; 2];
type SpherePoint = [f32; 3];

#[derive(Deserialize)]
struct Atlas {
    dots: Vec<Coordinate>,
    markers: HashMap<String, Coordinate>,
    // The reference rotates four opacities in asset order.
    #[serde(deserialize_with = "ordered_borders")]
    borders: Vec<(String, Vec<Vec<Coordinate>>)>,
    #[serde(skip)]
    bounds: Vec<[f32; 4]>,
}

impl Atlas {
    fn index_bounds(&mut self) {
        self.bounds = self
            .borders
            .iter()
            .map(|(_, rings)| {
                rings.iter().flatten().fold(
                    [
                        f32::INFINITY,
                        f32::INFINITY,
                        f32::NEG_INFINITY,
                        f32::NEG_INFINITY,
                    ],
                    |mut bounds, &[x, y]| {
                        bounds[0] = bounds[0].min(x);
                        bounds[1] = bounds[1].min(y);
                        bounds[2] = bounds[2].max(x);
                        bounds[3] = bounds[3].max(y);
                        bounds
                    },
                )
            })
            .collect();
    }

    fn country_at(&self, point: Coordinate) -> Option<usize> {
        let [x, y] = point;
        self.borders.iter().zip(&self.bounds).position(
            |((code, rings), &[min_x, min_y, max_x, max_y])| {
                code.len() == 2
                    && (min_x..=max_x).contains(&x)
                    && (min_y..=max_y).contains(&y)
                    && rings
                        .iter()
                        .fold(false, |inside, ring| inside ^ ring_contains(ring, point))
            },
        )
    }
}

fn ring_contains(ring: &[Coordinate], [x, y]: Coordinate) -> bool {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .fold(false, |inside, (&[ax, ay], &[bx, by])| {
            if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
                !inside
            } else {
                inside
            }
        })
}

pub fn load_projection(client: &kadooberry::Client) -> bool {
    client
        .native_ui_directory()
        .ok()
        .and_then(|path| std::fs::read(path.join("ui-map-projection")).ok())
        .is_some_and(|content| content == b"3d")
}

pub fn save_projection(client: &kadooberry::Client, globe: bool) -> Result<(), String> {
    crate::settings_guard::save_file(
        &client.native_ui_directory()?,
        "ui-map-projection",
        if globe { b"3d" } else { b"2d" },
    )
}

fn ordered_borders<'de, D>(decoder: D) -> Result<Vec<(String, Vec<Vec<Coordinate>>)>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Borders;
    impl<'de> serde::de::Visitor<'de> for Borders {
        type Value = Vec<(String, Vec<Vec<Coordinate>>)>;
        fn expecting(&self, format: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            format.write_str("an atlas of named geographic polygon rings")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> Result<Self::Value, M::Error> {
            let mut countries = Vec::with_capacity(map.size_hint().unwrap_or_default());
            while let Some(entry) = map.next_entry()? {
                countries.push(entry);
            }
            Ok(countries)
        }
    }
    decoder.deserialize_map(Borders)
}

#[derive(Clone, Default, PartialEq)]
pub struct MapRoute {
    pub from: Option<String>,
    pub to: Option<String>,
    pub active: bool,
    pub paused: bool,
    pub failed: bool,
    pub connecting: bool,
    pub reconnecting: bool,
    pub motion: bool,
}

impl MapRoute {
    fn coordinates(&self, atlas: &Atlas) -> [Option<Coordinate>; 2] {
        [&self.from, &self.to].map(|code| {
            code.as_ref()
                .and_then(|code| atlas.markers.get(code))
                .copied()
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Flat { detail: bool },
    Globe { yaw: f32, tilt: f32 },
}

#[derive(Clone, Copy, PartialEq)]
struct FlatCamera {
    center: Coordinate,
    zoom: f32,
}

impl FlatCamera {
    fn target(detail: bool, active: bool, [start, exit]: [Option<Coordinate>; 2]) -> Self {
        if let (true, Some(a), Some(b)) = (detail, start, exit) {
            let zoom = 3.6_f32
                .min(260. / (a[0] - b[0]).abs().max(1.))
                .min(85. / (a[1] - b[1]).abs().max(1.));
            if zoom > 1. {
                return Self {
                    center: [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5],
                    zoom,
                };
            }
        }
        Self {
            center: [0., 14.],
            zoom: if active { 1. } else { 0.96 },
        }
    }

    fn interpolate(self, to: Self, progress: f32) -> Self {
        let blend = |start, end| start + (end - start) * progress;
        Self {
            center: [
                blend(self.center[0], to.center[0]),
                blend(self.center[1], to.center[1]),
            ],
            zoom: blend(self.zoom, to.zoom),
        }
    }
}

#[derive(Clone, Copy)]
struct CameraTransition {
    id: u64,
    from: FlatCamera,
    to: FlatCamera,
}

#[derive(Default)]
struct CameraMotion {
    displayed: Option<FlatCamera>,
    transition: Option<CameraTransition>,
    generation: u64,
}

impl CameraMotion {
    fn retarget(&mut self, target: Option<FlatCamera>, animate: bool) -> Option<CameraTransition> {
        let (Some(from), Some(to), true) = (self.displayed, target, animate) else {
            self.displayed = target;
            self.transition = None;
            return None;
        };
        if from == to {
            self.transition = None;
        } else if self.transition.is_none_or(|transition| transition.to != to) {
            self.generation = self.generation.wrapping_add(1);
            self.transition = Some(CameraTransition {
                id: self.generation,
                from,
                to,
            });
        }
        self.transition
    }

    fn advance(&mut self, transition: CameraTransition, progress: f32) {
        if progress >= 1. {
            self.displayed = Some(transition.to);
            self.transition = None;
        } else {
            self.displayed = Some(transition.from.interpolate(transition.to, progress));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Projection {
    Flat(FlatCamera),
    Globe { yaw: f32, tilt: f32 },
}

pub struct ProjectionChanged(pub bool);
impl EventEmitter<ProjectionChanged> for RouteMap {}

pub struct RouteMap {
    atlas: Option<Arc<Atlas>>,
    route: MapRoute,
    view: View,
    palette: Palette,
    locale: Locale,
    projection: FocusHandle,
    canvas_focus: FocusHandle,
    drag: Option<(Point<Pixels>, f32, f32)>,
    hovered_country: Option<usize>,
    country_tooltip: design::PointerTooltip,
    camera: Rc<RefCell<CameraMotion>>,
    cache: Rc<RefCell<Option<(PaintKey, Geometry)>>>,
    _loading: Task<()>,
    _activation: Subscription,
}

#[derive(PartialEq)]
struct PaintKey {
    area: Bounds<Pixels>,
    space: Projection,
    route: MapRoute,
    ink: u32,
    surface: u32,
    good: u32,
}

#[derive(Default)]
struct Geometry {
    paths: Vec<(Path, Hsla)>,
    pins: Vec<(Point<Pixels>, Pixels, Hsla)>,
    flat: Option<(Point<Pixels>, Coordinate, f32)>,
    animated_arc: Option<[Point<Pixels>; 3]>,
    animated_exit: Option<Point<Pixels>>,
    reconnect_arc: Option<ReconnectArc>,
    connecting_arc: Option<ConnectingArc>,
}

impl RouteMap {
    pub fn new(
        l: Locale,
        p: Palette,
        globe: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let atlas = cx.background_executor().spawn(async { bundled_atlas() });
        let loading = cx.spawn(async move |view, cx| match atlas.await {
            Ok(atlas) => {
                let _ = view.update(cx, |view, cx| {
                    view.atlas = Some(atlas);
                    if matches!(view.view, View::Globe { .. }) {
                        view.view = view.centered_globe(&view.route);
                    }
                    cx.notify();
                });
            }
            Err(error) => eprintln!("Could not read the bundled route atlas: {error}"),
        });
        Self {
            atlas: None,
            route: MapRoute::default(),
            view: if globe {
                View::Globe {
                    yaw: 15.,
                    tilt: 24.,
                }
            } else {
                View::Flat { detail: false }
            },
            palette: p,
            locale: l,
            projection: cx.focus_handle(),
            canvas_focus: cx.focus_handle(),
            drag: None,
            hovered_country: None,
            country_tooltip: design::PointerTooltip::default(),
            camera: Rc::default(),
            cache: Rc::new(RefCell::new(None)),
            _loading: loading,
            _activation: cx.observe_window_activation(window, |_, _, cx| cx.notify()),
        }
    }

    pub fn appearance(&mut self, p: Palette, l: Locale, cx: &mut Context<Self>) {
        self.palette = p;
        self.locale = l;
        self.country_tooltip
            .update(|| self.country_tooltip_label(), p, l, cx);
        cx.notify();
    }

    pub fn update_route(&mut self, route: MapRoute, cx: &mut Context<Self>) {
        if self.route == route {
            return;
        }
        let old_countries = (&self.route.from, &self.route.to);
        if old_countries != (&route.from, &route.to) && matches!(self.view, View::Globe { .. }) {
            self.view = self.centered_globe(&route);
        }
        self.route = route;
        cx.notify();
    }

    fn centered_globe(&self, route: &MapRoute) -> View {
        let [start, end] = self
            .atlas
            .as_ref()
            .map_or([None; 2], |atlas| route.coordinates(atlas));
        let [lon, lat] = start.or(end).unwrap_or([15., 24.]);
        let [other_lon, other_lat] = end.unwrap_or([lon, lat]);
        let delta = (other_lon - lon + 180.).rem_euclid(360.) - 180.;
        View::Globe {
            yaw: lon + delta / 2.,
            tilt: (lat + other_lat) / 2.,
        }
    }

    fn switch(&mut self, cx: &mut Context<Self>) {
        self.view = match self.view {
            View::Flat { .. } => self.centered_globe(&self.route),
            View::Globe { .. } => View::Flat { detail: false },
        };
        self.drag = None;
        self.hovered_country = None;
        self.country_tooltip
            .update(SharedString::default, self.palette, self.locale, cx);
        cx.emit(ProjectionChanged(matches!(self.view, View::Globe { .. })));
        cx.notify();
    }

    fn hover_country(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let country = self.cache.borrow().as_ref().and_then(|(_, geometry)| {
            let (origin, [x, y], scale) = geometry.flat?;
            let delta = position - origin;
            self.atlas.as_ref()?.country_at([
                x + f32::from(delta.x) / scale,
                y - f32::from(delta.y) / scale,
            ])
        });
        if country != self.hovered_country {
            self.hovered_country = country;
            self.country_tooltip.update(
                || self.country_tooltip_label(),
                self.palette,
                self.locale,
                cx,
            );
        }
    }

    fn country_tooltip_label(&self) -> SharedString {
        self.hovered_country
            .and_then(|index| self.atlas.as_ref()?.borders.get(index))
            .and_then(|(code, _)| crate::servers::country_name(code))
            .map_or_else(SharedString::default, |name| self.locale.text(name))
    }

    fn marker_caption(&self, code: Option<&str>, fallback: &str) -> Div {
        let l = self.locale;
        l.row()
            .gap(px(4.))
            .min_w_0()
            .text_size(gpui::rems((12.) / 16.))
            .children(code.map(|code| design::flag(code).size(px(22.))))
            .child(div().truncate().child(code.map_or_else(
                || l.text(fallback),
                |code| l.text(crate::servers::country_name(code).unwrap_or(code)),
            )))
    }
}

impl Render for RouteMap {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let l = self.locale;
        let globe = matches!(self.view, View::Globe { .. });
        let detail = matches!(self.view, View::Flat { detail: true });
        let controls = globe || (self.route.from.is_some() && self.route.to.is_some());
        let height = if globe {
            (f32::from(window.viewport_size().width) * 0.24).clamp(195., 270.)
        } else {
            (f32::from(window.viewport_size().width) * 0.18).clamp(154., 215.)
        };
        let atlas = self.atlas.clone();
        let map = self.view;
        let route = self.route.clone();
        let cache = self.cache.clone();
        let coordinates = atlas
            .as_deref()
            .map_or([None; 2], |atlas| route.coordinates(atlas));
        let can_animate = route.motion && window.is_window_active() && !cx.reduce_motion();
        let animate = !globe
            && can_animate
            && route.active
            && !route.paused
            && (!route.failed || route.reconnecting || route.connecting)
            && coordinates.iter().all(Option::is_some);
        let camera = self.camera.clone();
        let flat_target = (!globe).then(|| FlatCamera::target(detail, route.active, coordinates));
        let transition = camera.borrow_mut().retarget(flat_target, can_animate);
        let displayed = camera.clone();
        let period = Duration::from_millis(if route.reconnecting || route.connecting {
            1350
        } else {
            3000
        });
        let progress = Rc::new(Cell::new(None));
        let paint_progress = progress.clone();
        let paint = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let Some(atlas) = atlas.as_ref() else {
                    return;
                };
                let ink = if route.paused {
                    p.warn
                } else if route.failed {
                    p.danger
                } else {
                    p.primary
                };
                let key = PaintKey {
                    area: bounds,
                    space: match map {
                        View::Flat { .. } => {
                            let Some(camera) = displayed.borrow().displayed else {
                                return;
                            };
                            Projection::Flat(camera)
                        }
                        View::Globe { yaw, tilt } => Projection::Globe { yaw, tilt },
                    },
                    route: route.clone(),
                    ink,
                    surface: p.surface,
                    good: p.good,
                };
                let mut cache = cache.borrow_mut();
                if cache.as_ref().is_none_or(|(prior, _)| *prior != key) {
                    let geometry = Geometry::build(atlas, &key);
                    *cache = Some((key, geometry));
                }
                if let Some((_, geometry)) = cache.as_ref() {
                    for (path, color) in &geometry.paths {
                        window.paint_path(path.clone(), *color);
                    }
                    let motion = paint_progress.get().map(|progress| {
                        if route.connecting {
                            ConnectingArc::step(progress) as f32 / CONNECTING_STEPS as f32
                        } else {
                            progress
                        }
                    });
                    if let Some(path) = geometry
                        .reconnect_arc
                        .as_ref()
                        .and_then(|arc| arc.path(motion.unwrap_or(0.)))
                    {
                        window.paint_path(path.clone(), rgb(ink));
                    }
                    if let Some(path) = geometry
                        .connecting_arc
                        .as_ref()
                        .and_then(|arc| arc.path(motion.unwrap_or(1.)))
                    {
                        window.paint_path(path.clone(), rgb(ink));
                    }
                    if let Some(t) = motion {
                        if let Some(exit) = geometry.animated_exit {
                            let radius = px(6. + t * 15.);
                            paint_disk(
                                window,
                                exit,
                                radius,
                                Hsla::from(rgb(ink)).opacity(0.45 * (1. - t)),
                            );
                        }
                        if let Some(arc) = geometry.animated_arc {
                            let position = arc_prefix(arc, t)[2];
                            paint_disk(window, position, px(3.), rgb(p.text).into());
                        }
                    }
                    for (center, radius, color) in &geometry.pins {
                        let bounds = Bounds::new(
                            *center - point(*radius, *radius),
                            size(*radius * 2., *radius * 2.),
                        );
                        window.paint_quad(quad(
                            bounds,
                            *radius,
                            *color,
                            px(0.),
                            transparent_black(),
                            Default::default(),
                        ));
                    }
                }
            },
        )
        .w_full()
        .h(px(height));
        let paint = if animate {
            paint
                .with_animation(
                    "route-traffic",
                    Animation::new(period).repeat_synced().with_max_fps(24.),
                    move |canvas, value| {
                        progress.set(Some(value));
                        canvas
                    },
                )
                .into_any_element()
        } else {
            paint.into_any_element()
        };
        let paint = if let Some(transition) = transition {
            paint
                .with_animation(
                    ("route-camera", transition.id),
                    Animation::new(Duration::from_millis(650))
                        .with_steps(15)
                        .with_easing(|progress| 1. - (1. - progress).powi(3)),
                    move |canvas, progress| {
                        camera.borrow_mut().advance(transition, progress);
                        canvas
                    },
                )
                .into_any_element()
        } else {
            paint
        };
        let target = cx.weak_entity();
        let tooltip_owner = target.clone();
        let button = design::activate(
            design::button(
                "map-projection",
                l.text(if globe { "2D" } else { "3D" }),
                p,
                Button::Secondary,
                &self.projection,
                globe,
                false,
            )
            .min_h(px(29.))
            .px(px(9.))
            .text_size(gpui::rems((12.) / 16.)),
            false,
            move |_, cx| {
                let _ = target.update(cx, RouteMap::switch);
            },
        );
        let picture = div()
            .id("route-atlas")
            .relative()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .track_focus(&self.canvas_focus)
            .tab_stop(controls)
            .when(globe, |element| element.cursor(CursorStyle::OpenHand))
            .when(controls && !globe, |element| element.cursor_pointer())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    if !controls {
                        return;
                    }
                    view.canvas_focus.focus(window, cx);
                    if let View::Globe { yaw, tilt } = view.view {
                        view.drag = Some((event.position, yaw, tilt));
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    view.drag = None;
                    if controls && !globe {
                        view.view = View::Flat { detail: !detail };
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, _| view.drag = None),
            )
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                if let Some((start, yaw, tilt)) = view.drag {
                    let delta = event.position - start;
                    view.view = View::Globe {
                        yaw: yaw - f32::from(delta.x) * 90. / height,
                        tilt: (tilt + f32::from(delta.y) * 90. / height).clamp(-89., 89.),
                    };
                    cx.notify();
                } else if !globe {
                    view.hover_country(event.position, cx);
                }
            }))
            .on_hover(cx.listener(|view, over: &bool, _, cx| {
                if !over && view.hovered_country.take().is_some() {
                    view.country_tooltip.update(
                        SharedString::default,
                        view.palette,
                        view.locale,
                        cx,
                    );
                }
            }))
            .when(!globe, |picture| {
                picture.tooltip(move |window, cx| {
                    tooltip_owner
                        .update(cx, |view, cx| {
                            view.hover_country(window.mouse_position(), cx);
                            let label = view.country_tooltip_label();
                            view.country_tooltip
                                .show(label, view.palette, view.locale, cx)
                        })
                        .unwrap_or_else(|_| cx.new(|_| design::Tooltip("".into(), p, l)).into())
                })
            })
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
                if controls {
                    let key = event.keystroke.key.as_str();
                    match view.view {
                        View::Flat { detail } if matches!(key, "enter" | "space") => {
                            view.view = View::Flat { detail: !detail }
                        }
                        View::Globe { yaw, tilt } => match key {
                            "left" => {
                                view.view = View::Globe {
                                    yaw: yaw - 12.,
                                    tilt,
                                }
                            }
                            "right" => {
                                view.view = View::Globe {
                                    yaw: yaw + 12.,
                                    tilt,
                                }
                            }
                            "up" => {
                                view.view = View::Globe {
                                    yaw,
                                    tilt: (tilt + 10.).min(89.),
                                }
                            }
                            "down" => {
                                view.view = View::Globe {
                                    yaw,
                                    tilt: (tilt - 10.).max(-89.),
                                }
                            }
                            _ => return,
                        },
                        _ => return,
                    }
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(paint);
        div()
            .relative()
            .w_full()
            .child(picture)
            .child(
                div()
                    .absolute()
                    .occlude()
                    .top(px(6.))
                    .when(l.rtl(), |el| el.left(px(4.)))
                    .when(!l.rtl(), |el| el.right(px(4.)))
                    .child(button),
            )
            .when(self.route.from.is_some() || self.route.to.is_some(), |el| {
                el.child(
                    l.row()
                        .justify_center()
                        .child(self.marker_caption(self.route.from.as_deref(), "—"))
                        .child(if l.rtl() { "←" } else { "→" })
                        .child(self.marker_caption(self.route.to.as_deref(), "—")),
                )
            })
    }
}

impl Geometry {
    fn path(&mut self, path: PathBuilder, color: impl Into<Hsla>) {
        if let Ok(path) = path.build() {
            self.paths.push((path, color.into()));
        }
    }

    fn build(atlas: &Atlas, key: &PaintKey) -> Self {
        let [start, exit] = key.route.coordinates(atlas);
        match key.space {
            Projection::Flat(camera) => Self::flat(atlas, key, start, exit, camera),
            Projection::Globe { yaw, tilt } => Self::globe(atlas, key, start, exit, yaw, tilt),
        }
    }

    fn flat(
        atlas: &Atlas,
        key: &PaintKey,
        start: Option<Coordinate>,
        exit: Option<Coordinate>,
        camera: FlatCamera,
    ) -> Self {
        let mut geometry = Self::default();
        let [width, height] = [
            f32::from(key.area.size.width),
            f32::from(key.area.size.height),
        ];
        let FlatCamera { center, zoom } = camera;
        let scale = (width / 366.).min(height / 150.) * zoom;
        if scale <= 0. {
            return geometry;
        }
        geometry.flat = Some((
            key.area.origin + point(px(width / 2.), px(height / 2.)),
            center,
            scale,
        ));
        let [longitude, latitude] = center;
        let lon_span = (width / 2. + 1.) / scale;
        let lat_span = (height / 2. + 1.) / scale;
        let project = |[lon, lat]: Coordinate| {
            key.area.origin
                + point(
                    px(width / 2. + (lon - center[0]) * scale),
                    px(height / 2. + (center[1] - lat) * scale),
                )
        };
        let mut land: [PathBuilder; 6] = std::array::from_fn(|_| PathBuilder::fill());
        let mut outlines = PathBuilder::stroke(px(0.8));
        let mut alternating = 0;
        for ((code, rings), &[west, south, east, north]) in atlas.borders.iter().zip(&atlas.bounds)
        {
            let index = if key.route.from.as_ref() == Some(code) {
                4
            } else if key.route.to.as_ref() == Some(code) {
                5
            } else {
                let i = alternating % 4;
                alternating += 1;
                i
            };
            if east < longitude - lon_span
                || west > longitude + lon_span
                || north < latitude - lat_span
                || south > latitude + lat_span
            {
                continue;
            }
            for ring in rings {
                if let Some((first, rest)) = ring.split_first() {
                    let first = project(*first);
                    land[index].move_to(first);
                    outlines.move_to(first);
                    for coord in rest {
                        let next = project(*coord);
                        land[index].line_to(next);
                        outlines.line_to(next);
                    }
                    land[index].close();
                    outlines.close();
                }
            }
        }
        for (path, color) in land.into_iter().zip([
            (key.ink << 8) | 49,
            (key.ink << 8) | 66,
            (key.ink << 8) | 84,
            (key.ink << 8) | 102,
            (key.good << 8) | 219,
            (key.ink << 8) | 219,
        ]) {
            geometry.path(path, rgba(color));
        }
        let mut dots = PathBuilder::fill();
        for dot in &atlas.dots {
            let center = project(*dot);
            if key.area.contains(&center) {
                circle(&mut dots, center, px((scale * 0.53).clamp(0.7, 1.65)));
            }
        }
        geometry.path(
            dots,
            rgba((key.ink << 8) | if key.route.active { 115 } else { 79 }),
        );
        geometry.path(outlines, rgba((key.surface << 8) | 242));
        let a = start.map(project);
        let b = exit.map(project);
        geometry.endpoints(key, a, b, height * 0.37);
        geometry
    }

    fn globe(
        atlas: &Atlas,
        key: &PaintKey,
        start: Option<Coordinate>,
        exit: Option<Coordinate>,
        yaw: f32,
        tilt: f32,
    ) -> Self {
        let mut geometry = Self::default();
        let center = key.area.center();
        let radius = key.area.size.width.min(key.area.size.height) * 0.465;
        let (s, c) = yaw.to_radians().sin_cos();
        let (st, ct) = tilt.to_radians().sin_cos();
        let project = |point: SpherePoint| {
            let [x, y, z] = point;
            let front = x * s + z * c;
            (
                center + gpui::point(radius * (x * c - z * s), radius * (front * st - y * ct)),
                front * ct + y * st,
            )
        };
        let mut base = PathBuilder::fill();
        circle(&mut base, center, radius);
        geometry.path(base, rgba((key.ink << 8) | 30));
        let mut boundary = PathBuilder::stroke(px(1.));
        circle(&mut boundary, center, radius);
        geometry.path(boundary, rgba((key.ink << 8) | 127));
        let mut outlines = PathBuilder::stroke(px(0.7));
        for (_, rings) in &atlas.borders {
            for ring in rings {
                let mut down = false;
                for coord in ring {
                    let (point, depth) = project(unit(*coord));
                    if depth > 0. {
                        if down {
                            outlines.line_to(point);
                        } else {
                            outlines.move_to(point);
                        }
                    }
                    down = depth > 0.;
                }
            }
        }
        geometry.path(outlines, rgba((key.ink << 8) | 153));
        let mut dots = PathBuilder::fill();
        for dot in &atlas.dots {
            let (p, z) = project(unit(*dot));
            if z > 0. {
                let d = px(0.75);
                dots.add_polygon(
                    &[
                        p + point(-d, -d),
                        p + point(d, -d),
                        p + point(d, d),
                        p + point(-d, d),
                    ],
                    true,
                );
            }
        }
        geometry.path(dots, rgba((key.ink << 8) | 184));
        let visible = |coord| {
            let (p, z) = project(unit(coord));
            (z >= 0.).then_some(p)
        };
        geometry.endpoints(
            key,
            start.and_then(visible),
            exit.and_then(visible),
            f32::from(radius) * 0.42,
        );
        geometry
    }

    fn endpoints(
        &mut self,
        key: &PaintKey,
        start: Option<Point<Pixels>>,
        exit: Option<Point<Pixels>>,
        max_lift: f32,
    ) {
        if let (true, Some(a), Some(b)) = (key.route.active, start, exit) {
            let delta = b - a;
            let flat = matches!(key.space, Projection::Flat(_));
            let lift = if flat {
                (f32::from(delta.x).hypot(f32::from(delta.y)) * 0.52)
                    .max(17.)
                    .min(max_lift)
            } else {
                max_lift
            };
            let control = a + delta * 0.5 - point(px(0.), px(lift));
            let arc = [a, control, b];
            if flat {
                self.animated_arc = Some(arc);
            }
            if flat && key.route.reconnecting {
                self.reconnect_arc = Some(ReconnectArc::new(arc));
            } else if flat && key.route.connecting {
                self.connecting_arc = Some(ConnectingArc {
                    points: arc,
                    paths: Box::new(std::array::from_fn(|_| OnceCell::new())),
                });
            } else {
                self.path(route_stroke(arc), rgb(key.ink));
            }
        }
        self.animated_exit = exit;
        for (pos, color) in [(start, key.good), (exit, key.ink)] {
            if let Some(pos) = pos {
                self.pins.push((pos, px(5.), rgb(key.surface).into()));
                self.pins.push((pos, px(3.4), rgb(color).into()));
            }
        }
    }
}

const CONNECTING_STEPS: usize = 32;

struct ConnectingArc {
    points: [Point<Pixels>; 3],
    paths: Box<[OnceCell<Option<Path>>; CONNECTING_STEPS + 1]>,
}

impl ConnectingArc {
    fn step(progress: f32) -> usize {
        (progress * CONNECTING_STEPS as f32).round() as usize
    }

    fn path(&self, progress: f32) -> Option<&Path> {
        let step = Self::step(progress);
        if step == 0 {
            return None;
        }
        self.paths[step]
            .get_or_init(|| {
                route_stroke(arc_prefix(
                    self.points,
                    step as f32 / CONNECTING_STEPS as f32,
                ))
                .build()
                .ok()
            })
            .as_ref()
    }
}

fn arc_prefix([start, control, end]: [Point<Pixels>; 3], t: f32) -> [Point<Pixels>; 3] {
    let left = start + (control - start) * t;
    let right = control + (end - control) * t;
    [start, left, left + (right - left) * t]
}

fn route_stroke([start, control, end]: [Point<Pixels>; 3]) -> PathBuilder {
    let mut stroke = PathBuilder::stroke(px(2.));
    stroke.move_to(start);
    stroke.curve_to(end, control);
    stroke
}

const ROUTE_DASH: usize = 6;
const ROUTE_GAP: usize = 5;
const DASH_CYCLE: usize = ROUTE_DASH + ROUTE_GAP;

struct ReconnectArc {
    points: [Point<Pixels>; 3],
    phases: [OnceCell<Option<Path>>; DASH_CYCLE],
}

impl ReconnectArc {
    fn new(points: [Point<Pixels>; 3]) -> Self {
        Self {
            points,
            phases: std::array::from_fn(|_| OnceCell::new()),
        }
    }

    fn path(&self, progress: f32) -> Option<&Path> {
        // The reference shifts forward by 33 px per loop, three times the dash period.
        let phase = (progress * (3 * DASH_CYCLE) as f32) as usize % DASH_CYCLE;
        self.phases[phase]
            .get_or_init(|| {
                let stroke = route_stroke(self.points);
                if phase == 0 {
                    return stroke
                        .dash_array(&[px(ROUTE_DASH as f32), px(ROUTE_GAP as f32)])
                        .build()
                        .ok();
                }
                let [start, control, end] = self.points;
                let upper_length =
                    ((control - start).magnitude() + (end - control).magnitude()) as f32;
                stroke
                    .dash_array(&Self::shifted_pattern(phase, upper_length))
                    .build()
                    .ok()
            })
            .as_ref()
    }

    fn shifted_pattern(phase: usize, upper_length: f32) -> Vec<Pixels> {
        // GPUI has no dash-offset API. Start with the visible tail of the preceding
        // dash and supply enough complete periods that the prefix never repeats.
        let periods = (upper_length / DASH_CYCLE as f32).ceil() as usize + 1;
        let mut pattern = Vec::with_capacity((periods + 1) * 2);
        pattern.push(px(phase.saturating_sub(ROUTE_GAP) as f32));
        pattern.push(px(phase.min(ROUTE_GAP) as f32));
        for _ in 0..periods {
            pattern.extend([px(ROUTE_DASH as f32), px(ROUTE_GAP as f32)]);
        }
        pattern
    }
}

fn paint_disk(window: &mut Window, center: Point<Pixels>, radius: Pixels, color: Hsla) {
    window.paint_quad(quad(
        Bounds::new(
            center - point(radius, radius),
            size(radius * 2., radius * 2.),
        ),
        radius,
        color,
        px(0.),
        transparent_black(),
        Default::default(),
    ));
}

fn unit([lon, lat]: Coordinate) -> SpherePoint {
    let (sl, cl) = lon.to_radians().sin_cos();
    let (st, ct) = lat.to_radians().sin_cos();
    [ct * sl, st, ct * cl]
}

fn circle(path: &mut PathBuilder, center: Point<Pixels>, radius: Pixels) {
    let radius_quarter = radius * 0.552_284_8;
    let [left, top, right, bottom] = [
        center + point(-radius, px(0.)),
        center + point(px(0.), -radius),
        center + point(radius, px(0.)),
        center + point(px(0.), radius),
    ];
    path.move_to(right);
    path.cubic_bezier_to(
        bottom,
        right + point(px(0.), radius_quarter),
        bottom + point(radius_quarter, px(0.)),
    );
    path.cubic_bezier_to(
        left,
        bottom + point(-radius_quarter, px(0.)),
        left + point(px(0.), radius_quarter),
    );
    path.cubic_bezier_to(
        top,
        left + point(px(0.), -radius_quarter),
        top + point(-radius_quarter, px(0.)),
    );
    path.cubic_bezier_to(
        right,
        top + point(radius_quarter, px(0.)),
        right + point(px(0.), -radius_quarter),
    );
    path.close();
}

#[cfg(test)]
mod tests {
    use super::{Atlas, CameraMotion, ConnectingArc, FlatCamera, ReconnectArc, arc_prefix, unit};
    use gpui::{point, px};

    #[test]
    fn flat_zoom_retargets_from_the_displayed_camera_and_respects_static_mode() {
        let coordinates = [Some([2., 49.]), Some([12., 45.])];
        let home = FlatCamera::target(false, true, coordinates);
        let zoom = FlatCamera::target(true, true, coordinates);
        let mut camera = CameraMotion::default();
        assert!(camera.retarget(Some(home), true).is_none());
        assert_eq!(zoom.center, [7., 47.]);
        assert_eq!(zoom.zoom, 3.6);

        let zooming = camera.retarget(Some(zoom), true).unwrap();
        camera.advance(zooming, 0.75);
        let displayed = camera.displayed.unwrap();
        assert!(displayed.zoom > home.zoom && displayed.zoom < zoom.zoom);
        assert_eq!(camera.retarget(Some(zoom), true).unwrap().id, zooming.id);

        let reversing = camera.retarget(Some(home), true).unwrap();
        assert_ne!(reversing.id, zooming.id);
        assert!(reversing.from == displayed);
        assert!(camera.retarget(Some(home), false).is_none());
        assert!(camera.displayed == Some(home));
    }

    #[test]
    fn reconnect_dashes_advance_and_cache_the_reference_pattern() {
        let early = ReconnectArc::shifted_pattern(3, 30.);
        let late = ReconnectArc::shifted_pattern(8, 30.);
        assert_eq!(early[..4], [px(0.), px(3.), px(6.), px(5.)]);
        assert_eq!(late[..4], [px(3.), px(5.), px(6.), px(5.)]);
        assert!(early.iter().copied().sum::<gpui::Pixels>() > px(30.));

        let arc = ReconnectArc::new([
            point(px(0.), px(25.)),
            point(px(40.), px(0.)),
            point(px(90.), px(25.)),
        ]);
        let initial = arc.path(0.).unwrap();
        let moving = arc.path(0.1).unwrap();
        assert!(!std::ptr::eq(initial, moving));
        assert!(std::ptr::eq(initial, arc.path(1.).unwrap()));
        assert!(std::ptr::eq(moving, arc.path(0.1).unwrap()));
    }

    #[test]
    fn connecting_stroke_ends_at_the_moving_dot_and_caches_its_frames() {
        let points = [
            point(px(0.), px(0.)),
            point(px(20.), px(-16.)),
            point(px(40.), px(0.)),
        ];
        assert_eq!(arc_prefix(points, 0.5)[2], point(px(20.), px(-8.)));
        assert_eq!(arc_prefix(points, 1.), points);
        let arc = ConnectingArc {
            points,
            paths: Box::new(std::array::from_fn(|_| std::cell::OnceCell::new())),
        };
        assert!(arc.path(0.).is_none());
        let half = arc.path(0.5).unwrap();
        assert!(std::ptr::eq(half, arc.path(0.5).unwrap()));
        assert!(!std::ptr::eq(half, arc.path(1.).unwrap()));
    }

    #[test]
    fn flat_hit_testing_resolves_land_but_not_ocean() {
        let atlas = super::bundled_atlas().unwrap();
        let paris = atlas.country_at([2.35, 48.86]).unwrap();
        assert_eq!(atlas.borders[paris].0, "FR");
        assert!(atlas.country_at([-145., 0.]).is_none());
    }

    #[test]
    fn offline_atlas_and_sphere_are_available() {
        let atlas: Atlas =
            serde_json::from_str(include_str!("../../windows/web/atlas.json")).unwrap();
        assert!(atlas.markers.contains_key("IR"));
        assert!(!atlas.borders.is_empty());
        assert_eq!(unit([0., 0.]), [0., 0., 1.]);
        let sample = unit([15., 24.]);
        let length_squared: f32 = sample
            .into_iter()
            .map(|component| component * component)
            .sum();
        assert!((length_squared - 1.).abs() < 0.000_01);
    }
}

fn mini_backdrop() -> &'static Arc<RenderImage> {
    static BACKDROP: OnceLock<Arc<RenderImage>> = OnceLock::new();
    BACKDROP.get_or_init(|| {
        let (width, height) = (96, 24);
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let nx = 2. * (x as f32 + 0.5) / width as f32 - 1.;
                let ny = 2. * (y as f32 + 0.5) / height as f32 - 1.;
                let fade = (1. - nx.hypot(ny) / (std::f32::consts::SQRT_2 * 0.7)).max(0.);
                pixels.extend_from_slice(&[0x46, 0x27, 0x32, (255. * fade) as u8]);
            }
        }
        let frame = ImageFrame::from_bgra(width as u32, height as u32, pixels, Duration::ZERO)
            .expect("fixed mini map backdrop dimensions");
        Arc::new(RenderImage::from_frames([frame]))
    })
}

/// Compact reference projection. Geometry is rebuilt only for a new area or endpoint.
pub(crate) struct MiniMap {
    atlas: Option<Arc<Atlas>>,
    country: Option<&'static str>,
    cache: Rc<RefCell<Option<(Bounds<Pixels>, Option<&'static str>, Geometry)>>>,
    _loading: Task<()>,
}

impl MiniMap {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let atlas = cx.background_executor().spawn(async { bundled_atlas() });
        let loading = cx.spawn(async move |view, cx| {
            if let Ok(atlas) = atlas.await {
                let _ = view.update(cx, |view, cx| {
                    view.atlas = Some(atlas);
                    cx.notify();
                });
            }
        });
        Self {
            atlas: None,
            country: None,
            cache: Rc::new(RefCell::new(None)),
            _loading: loading,
        }
    }

    pub fn country(&mut self, country: Option<&'static str>, cx: &mut Context<Self>) {
        if self.country != country {
            self.country = country;
            cx.notify();
        }
    }
}

impl Render for MiniMap {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let atlas = self.atlas.clone();
        let country = self.country;
        let cache = self.cache.clone();
        div().w_full().h(px(72.)).overflow_hidden().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let _ = window.paint_image(
                        bounds,
                        bounds,
                        Default::default(),
                        mini_backdrop().clone(),
                        0,
                        false,
                    );
                    let Some(atlas) = &atlas else { return };
                    let mut cache = cache.borrow_mut();
                    if cache
                        .as_ref()
                        .is_none_or(|(area, code, _)| *area != bounds || *code != country)
                    {
                        let mut geometry = Geometry::default();
                        let sx = f32::from(bounds.size.width) / 560.;
                        let sy = f32::from(bounds.size.height) / 144.;
                        let project = |[x, y]: Coordinate| {
                            bounds.origin + point(px((280. + x) * sx), px((85. - y) * sy))
                        };
                        let mut dots = PathBuilder::fill();
                        for coord in &atlas.dots {
                            let p = project(*coord);
                            dots.move_to(p);
                            dots.line_to(p + point(px(1.5 * sx), px(0.)));
                            dots.line_to(p + point(px(1.5 * sx), px(1.5 * sy)));
                            dots.line_to(p + point(px(0.), px(1.5 * sy)));
                            dots.close();
                        }
                        geometry.path(dots, rgb(0x9477bd));
                        let mut outlines = PathBuilder::stroke(px(0.45));
                        for (_, rings) in &atlas.borders {
                            for ring in rings {
                                if let Some((first, rest)) = ring.split_first() {
                                    outlines.move_to(project(*first));
                                    for coord in rest {
                                        outlines.line_to(project(*coord));
                                    }
                                    outlines.close();
                                }
                            }
                        }
                        geometry.path(outlines, rgb(0x17171f));
                        if let Some(marker) = country.and_then(|code| atlas.markers.get(code)) {
                            let mut pin = PathBuilder::fill();
                            circle(&mut pin, project(*marker), px(3.));
                            geometry.path(pin, rgb(0xe5d8ff));
                        }
                        *cache = Some((bounds, country, geometry));
                    }
                    if let Some((_, _, geometry)) = cache.as_ref() {
                        for (path, color) in &geometry.paths {
                            window.paint_path(path.clone(), *color);
                        }
                    }
                },
            )
            .size_full(),
        )
    }
}
