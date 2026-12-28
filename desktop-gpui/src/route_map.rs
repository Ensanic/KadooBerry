//! Native flat route map and interactive globe using the existing offline atlas.
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use gpui::{prelude::*, *};
use serde::Deserialize;

use crate::design::{self, Button, Locale, Palette};

type Coordinate = [f32; 2];
type SpherePoint = [f32; 3];

#[derive(Deserialize)]
struct Atlas {
    dots: Vec<Coordinate>,
    markers: HashMap<String, Coordinate>,
    // The reference rotates four opacities in asset order.
    #[serde(deserialize_with = "ordered_borders")]
    borders: Vec<(String, Vec<Vec<Coordinate>>)>,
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
    pub reconnecting: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Flat { detail: bool },
    Globe { yaw: f32, tilt: f32 },
}

pub struct RouteMap {
    atlas: Option<Arc<Atlas>>,
    route: MapRoute,
    view: View,
    palette: Palette,
    locale: Locale,
    projection: FocusHandle,
    canvas_focus: FocusHandle,
    drag: Option<(Point<Pixels>, f32, f32)>,
    cache: Rc<RefCell<Option<(PaintKey, Geometry)>>>,
    _loading: Task<()>,
}

#[derive(PartialEq)]
struct PaintKey {
    area: Bounds<Pixels>,
    space: View,
    route: MapRoute,
    ink: u32,
    surface: u32,
    good: u32,
}

#[derive(Default)]
struct Geometry {
    paths: Vec<(Path, Hsla)>,
    pins: Vec<(Point<Pixels>, Pixels, Hsla)>,
}

impl RouteMap {
    pub fn new(l: Locale, p: Palette, cx: &mut Context<Self>) -> Self {
        let atlas = cx.background_executor().spawn(async {
            serde_json::from_str::<Atlas>(include_str!("../../windows/web/atlas.json"))
                .map(Arc::new)
        });
        let loading = cx.spawn(async move |view, cx| match atlas.await {
            Ok(atlas) => {
                let _ = view.update(cx, |view, cx| {
                    view.atlas = Some(atlas);
                    cx.notify();
                });
            }
            Err(error) => eprintln!("Could not read the bundled route atlas: {error}"),
        });
        Self {
            atlas: None,
            route: MapRoute::default(),
            view: View::Flat { detail: false },
            palette: p,
            locale: l,
            projection: cx.focus_handle(),
            canvas_focus: cx.focus_handle(),
            drag: None,
            cache: Rc::new(RefCell::new(None)),
            _loading: loading,
        }
    }

    pub fn appearance(&mut self, p: Palette, l: Locale, cx: &mut Context<Self>) {
        self.palette = p;
        self.locale = l;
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
        let start = self
            .atlas
            .as_ref()
            .and_then(|atlas| route.from.as_ref().and_then(|code| atlas.markers.get(code)))
            .copied();
        let end = self
            .atlas
            .as_ref()
            .and_then(|atlas| route.to.as_ref().and_then(|code| atlas.markers.get(code)))
            .copied();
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
        cx.notify();
    }

    fn marker_caption(&self, code: Option<&str>, fallback: &str) -> Div {
        let l = self.locale;
        l.row()
            .gap(px(4.))
            .min_w_0()
            .text_size(gpui::rems((12.) / 16.))
            .children(code.map(design::flag))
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
                    space: map,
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
        let target = cx.weak_entity();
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
                }
            }))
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
        let start = key
            .route
            .from
            .as_ref()
            .and_then(|code| atlas.markers.get(code))
            .copied();
        let exit = key
            .route
            .to
            .as_ref()
            .and_then(|code| atlas.markers.get(code))
            .copied();
        match key.space {
            View::Flat { detail } => Self::flat(atlas, key, start, exit, detail),
            View::Globe { yaw, tilt } => Self::globe(atlas, key, start, exit, yaw, tilt),
        }
    }

    fn flat(
        atlas: &Atlas,
        key: &PaintKey,
        start: Option<Coordinate>,
        exit: Option<Coordinate>,
        detail: bool,
    ) -> Self {
        let mut geometry = Self::default();
        let [width, height] = [
            f32::from(key.area.size.width),
            f32::from(key.area.size.height),
        ];
        let mut center = [0., 14.];
        let mut zoom = if key.route.active { 1. } else { 0.96 };
        if let (true, Some(a), Some(b)) = (detail, start, exit) {
            let scale = 3.6_f32
                .min(260. / (a[0] - b[0]).abs().max(1.))
                .min(85. / (a[1] - b[1]).abs().max(1.));
            if scale > 1. {
                zoom = scale;
                center = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
            }
        }
        let scale = (width / 366.).min(height / 150.) * zoom;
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
        for (code, rings) in &atlas.borders {
            let index = if key.route.from.as_ref() == Some(code) {
                4
            } else if key.route.to.as_ref() == Some(code) {
                5
            } else {
                let i = alternating % 4;
                alternating += 1;
                i
            };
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
            let distance = f32::from(delta.x).hypot(f32::from(delta.y));
            let lift = (distance * 0.52).max(17.).min(max_lift);
            let mut path = PathBuilder::stroke(px(2.));
            if key.route.reconnecting {
                path = path.dash_array(&[px(6.), px(5.)]);
            }
            path.move_to(a);
            path.curve_to(b, a + delta * 0.5 - point(px(0.), px(lift)));
            self.path(path, rgb(key.ink));
        }
        for (pos, color) in [(start, key.good), (exit, key.ink)] {
            if let Some(pos) = pos {
                self.pins.push((pos, px(5.), rgb(key.surface).into()));
                self.pins.push((pos, px(3.4), rgb(color).into()));
            }
        }
    }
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
    use super::{Atlas, unit};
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
