//! Lucide icons (ISC licence, icons/LICENSE), read into figures that a backend strokes with a round pen 2 units wide (ui-components.md, Icons).

/// The grid the icons are drawn on.
pub const GRID: f32 = 24.0;
/// The pen's width on that grid.
pub const STROKE: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    ArrowLeftRight,
    Bell,
    BellOff,
    BookHeadphones,
    Calendar,
    CalendarDays,
    CalendarX,
    Check,
    Clock,
    Download,
    ChevronsUpDown,
    Ellipsis,
    Eye,
    EyeOff,
    Film,
    GripVertical,
    History,
    House,
    Inbox,
    Info,
    Layers,
    Lock,
    LogOut,
    Music,
    Pencil,
    Play,
    Plus,
    RefreshCw,
    RotateCcw,
    Search,
    Settings,
    Sparkles,
    Smartphone,
    SquarePlay,
    Tv,
    Undo2,
    User,
    UserPlus,
    Users,
    X,
}

impl Icon {
    fn svg(self) -> &'static str {
        macro_rules! lucide {
            ($name:literal) => {
                include_str!(concat!("../icons/", $name, ".svg"))
            };
        }
        match self {
            Self::ArrowLeftRight => lucide!("arrow-left-right"),
            Self::BookHeadphones => lucide!("book-headphones"),
            Self::Layers => lucide!("layers"),
            Self::Music => lucide!("music"),
            Self::Calendar => lucide!("calendar"),
            Self::CalendarDays => lucide!("calendar-days"),
            Self::CalendarX => lucide!("calendar-x"),
            Self::Check => lucide!("check"),
            Self::ChevronsUpDown => lucide!("chevrons-up-down"),
            Self::Ellipsis => lucide!("ellipsis"),
            Self::Eye => lucide!("eye"),
            Self::EyeOff => lucide!("eye-off"),
            Self::Film => lucide!("film"),
            Self::GripVertical => lucide!("grip-vertical"),
            Self::House => lucide!("house"),
            Self::Info => lucide!("info"),
            Self::Lock => lucide!("lock"),
            Self::LogOut => lucide!("log-out"),
            Self::Pencil => lucide!("pencil"),
            Self::Play => lucide!("play"),
            Self::Plus => lucide!("plus"),
            Self::RefreshCw => lucide!("refresh-cw"),
            Self::RotateCcw => lucide!("rotate-ccw"),
            Self::Search => lucide!("search"),
            Self::Sparkles => lucide!("sparkles"),
            Self::Smartphone => lucide!("smartphone"),
            Self::SquarePlay => lucide!("square-play"),
            Self::Tv => lucide!("tv"),
            Self::Undo2 => lucide!("undo-2"),
            Self::User => lucide!("user"),
            Self::UserPlus => lucide!("user-plus"),
            Self::Users => lucide!("users"),
            Self::History => lucide!("history"),
            Self::Inbox => lucide!("inbox"),
            Self::Settings => lucide!("settings"),
            Self::Bell => lucide!("bell"),
            Self::BellOff => lucide!("bell-off"),
            Self::Clock => lucide!("clock"),
            Self::Download => lucide!("download"),
            Self::X => lucide!("x"),
        }
    }

    pub fn figures(self) -> Vec<Figure> {
        parse(self.svg())
    }
}

/// The library toolbar's filled glyphs (Sort, Filter, Clear filters), on the same 24-unit grid: Material icons
/// (Apache 2.0), the paths Bale's XAML toolbar draws (Controls/LibraryBrowseToolbar.xaml). Filled, not stroked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    Sort,
    Filter,
    Clear,
    /// The Explore all end card's arrow (Themes/Skyline.xaml SkylineExploreAllCardStyle).
    Arrow,
    /// Detail's Play/Resume: Lucide's play triangle, filled (ui-pages B.1, decisions #25).
    Play,
    /// The Calendar filter's ▾ (CalendarPage.Filter.cs): the full grid wide, 3.6 : 2 high, from the top edge.
    Caret,
}

impl Glyph {
    fn data(self) -> &'static str {
        match self {
            Self::Sort => {
                "M16,17.01 L16,3 L14,3 L14,17.01 L11,17.01 L15,21 L19,17.01 Z M9,3 L5,6.99 L8,6.99 L8,21 L10,21 L10,6.99 L13,6.99 Z"
            }
            Self::Filter => {
                "M10,18 L14,18 L14,16 L10,16 Z M3,6 L3,8 L21,8 L21,6 Z M6,13 L18,13 L18,11 L6,11 Z"
            }
            Self::Play => "M6,3 L20,12 L6,21 Z",
            Self::Caret => "M0,0 L24,0 L12,13.333 Z",
            Self::Arrow => {
                "M12,4 L10.59,5.41 L16.17,11 L4,11 L4,13 L16.17,13 L10.59,18.59 L12,20 L20,12 Z"
            }
            Self::Clear => {
                "M12,2 C6.47,2 2,6.47 2,12 C2,17.53 6.47,22 12,22 C17.53,22 22,17.53 22,12 C22,6.47 17.53,2 12,2 Z M12,20 C7.59,20 4,16.41 4,12 C4,7.59 7.59,4 12,4 C16.41,4 20,7.59 20,12 C20,16.41 16.41,20 12,20 Z M15.59,7 L12,10.59 L8.41,7 L7,8.41 L10.59,12 L7,15.59 L8.41,17 L12,13.41 L15.59,17 L17,15.59 L13.41,12 L17,8.41 Z"
            }
        }
    }

    pub fn figures(self) -> Vec<Figure> {
        path(self.data())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Line(Point),
    Cubic(Point, Point, Point),
    /// As SVG's arc: radii, rotation in degrees, and which of the four arcs.
    Arc {
        radius: Point,
        rotation: f32,
        large: bool,
        clockwise: bool,
        to: Point,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub start: Point,
    pub segments: Vec<Segment>,
    pub closed: bool,
}

/// The shapes of an SVG file made of `path`, `circle`, `rect` and `polyline` elements, as Lucide's are. Anything else
/// in it is left out (the tests read every icon above).
fn parse(svg: &str) -> Vec<Figure> {
    let mut figures = Vec::new();
    for element in svg.split('<').skip(1) {
        let name = element.split_whitespace().next().unwrap_or_default();
        let number = |key: &str| {
            attribute(element, key)
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(0.0)
        };
        match name {
            "path" => figures.extend(attribute(element, "d").map(path).unwrap_or_default()),
            "circle" => {
                let (x, y, r) = (number("cx"), number("cy"), number("r"));
                let half = |x: f32| arc(r, Point { x, y });
                figures.push(Figure {
                    start: Point { x: x - r, y },
                    segments: vec![half(x + r), half(x - r)],
                    closed: true,
                });
            }
            "rect" => {
                let (left, top, r) = (number("x"), number("y"), number("rx"));
                let (right, bottom) = (left + number("width"), top + number("height"));
                let at = |x, y| Point { x, y };
                figures.push(Figure {
                    start: at(left + r, top),
                    segments: vec![
                        Segment::Line(at(right - r, top)),
                        arc(r, at(right, top + r)),
                        Segment::Line(at(right, bottom - r)),
                        arc(r, at(right - r, bottom)),
                        Segment::Line(at(left + r, bottom)),
                        arc(r, at(left, bottom - r)),
                        Segment::Line(at(left, top + r)),
                        arc(r, at(left + r, top)),
                    ],
                    closed: true,
                });
            }
            "polyline" | "polygon" => {
                let mut reader = Reader(attribute(element, "points").unwrap_or_default());
                let mut points = std::iter::from_fn(|| reader.point());
                if let Some(start) = points.next() {
                    figures.push(Figure {
                        start,
                        segments: points.map(Segment::Line).collect(),
                        closed: name == "polygon",
                    });
                }
            }
            _ => {}
        }
    }
    figures
}

fn arc(r: f32, to: Point) -> Segment {
    Segment::Arc {
        radius: Point { x: r, y: r },
        rotation: 0.0,
        large: false,
        clockwise: true,
        to,
    }
}

fn attribute<'a>(element: &'a str, key: &str) -> Option<&'a str> {
    let start = element.find(&format!(" {key}=\""))? + key.len() + 3;
    element[start..].split('"').next()
}

/// The figures of a path's data, up to the first command it doesn't know.
/// Any SVG path data on the grid, read as the glyphs are.
pub fn figures_of(data: &str) -> Vec<Figure> {
    path(data)
}

fn path(data: &str) -> Vec<Figure> {
    let mut reader = Reader(data);
    let mut figures: Vec<Figure> = Vec::new();
    let mut at = Point { x: 0.0, y: 0.0 };
    let mut command = ' ';
    // The end of the last curve's handle, for a smooth curve after it.
    let mut handle = None;
    loop {
        if let Some(next) = reader.command() {
            command = next;
        } else if reader.0.trim().is_empty() {
            return figures;
        } else if command == 'M' {
            // More points after a move are lines.
            command = 'L';
        } else if command == 'm' {
            command = 'l';
        }
        let origin = if command.is_ascii_lowercase() {
            at
        } else {
            Point { x: 0.0, y: 0.0 }
        };
        let from = |p: Point| Point {
            x: p.x + origin.x,
            y: p.y + origin.y,
        };
        let mut step = || -> Option<Option<Segment>> {
            let previous = handle.take();
            Some(match command.to_ascii_lowercase() {
                'm' => {
                    let start = from(reader.point()?);
                    figures.push(Figure {
                        start,
                        segments: Vec::new(),
                        closed: false,
                    });
                    at = start;
                    None
                }
                'z' => {
                    let figure = figures.last_mut()?;
                    figure.closed = true;
                    at = figure.start;
                    None
                }
                'l' => Some(Segment::Line(from(reader.point()?))),
                'h' => Some(Segment::Line(Point {
                    x: reader.number()? + origin.x,
                    y: at.y,
                })),
                'v' => Some(Segment::Line(Point {
                    x: at.x,
                    y: reader.number()? + origin.y,
                })),
                kind @ ('c' | 's') => {
                    let first = if kind == 'c' {
                        from(reader.point()?)
                    } else {
                        previous.map_or(at, |p: Point| Point {
                            x: 2.0 * at.x - p.x,
                            y: 2.0 * at.y - p.y,
                        })
                    };
                    let second = from(reader.point()?);
                    handle = Some(second);
                    Some(Segment::Cubic(first, second, from(reader.point()?)))
                }
                'a' => Some(Segment::Arc {
                    radius: reader.point()?,
                    rotation: reader.number()?,
                    large: reader.flag()?,
                    clockwise: reader.flag()?,
                    to: from(reader.point()?),
                }),
                _ => return None,
            })
        };
        match step() {
            None => return figures,
            Some(None) => {}
            Some(Some(segment)) => {
                at = match segment {
                    Segment::Line(to) | Segment::Cubic(_, _, to) | Segment::Arc { to, .. } => to,
                };
                if let Some(figure) = figures.last_mut() {
                    figure.segments.push(segment);
                }
            }
        }
    }
}

/// Reads numbers as SVG packs them: a comma, a space, a sign or a second point ends one.
struct Reader<'a>(&'a str);

impl Reader<'_> {
    fn skip(&mut self) {
        self.0 = self
            .0
            .trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }

    fn command(&mut self) -> Option<char> {
        self.skip();
        let next = self.0.chars().next().filter(char::is_ascii_alphabetic)?;
        self.0 = &self.0[1..];
        Some(next)
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let mut point = false;
        let end = self
            .0
            .char_indices()
            .find(|&(i, c)| match c {
                '-' | '+' => i > 0,
                '.' => std::mem::replace(&mut point, true),
                _ => !c.is_ascii_digit(),
            })
            .map_or(self.0.len(), |(i, _)| i);
        let (number, rest) = self.0.split_at(end);
        self.0 = rest;
        number.parse().ok()
    }

    /// An arc's flag is one digit, which needs nothing after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = match self.0.as_bytes().first()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.0 = &self.0[1..];
        Some(flag)
    }

    fn point(&mut self) -> Option<Point> {
        Some(Point {
            x: self.number()?,
            y: self.number()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    #[test]
    fn reads_packed_numbers_flags_and_relative_commands() {
        let figures = path("m21 21-4.3-4.3M1 2h3v-.5.5a1.5 1 0 01.5.5z");
        assert_eq!(figures[0].start, at(21.0, 21.0));
        assert_eq!(figures[0].segments, [Segment::Line(at(16.7, 16.7))]);
        assert!(!figures[0].closed);
        assert_eq!(figures[1].start, at(1.0, 2.0));
        assert_eq!(
            figures[1].segments,
            [
                Segment::Line(at(4.0, 2.0)),
                Segment::Line(at(4.0, 1.5)),
                Segment::Line(at(4.0, 2.0)),
                Segment::Arc {
                    radius: at(1.5, 1.0),
                    rotation: 0.0,
                    large: false,
                    clockwise: true,
                    to: at(4.5, 2.5),
                }
            ]
        );
        assert!(figures[1].closed);
    }

    #[test]
    fn a_smooth_curve_mirrors_the_last_handle() {
        let figures = path("M0 0C1 1 2 2 3 2S5 5 6 6");
        assert_eq!(
            figures[0].segments[1],
            Segment::Cubic(at(4.0, 2.0), at(5.0, 5.0), at(6.0, 6.0))
        );
    }

    #[test]
    fn every_icon_is_read_whole_and_stays_on_its_grid() {
        for (icon, figures, segments) in [
            (Icon::Calendar, 4, 11),
            (Icon::CalendarDays, 10, 17),
            (Icon::CalendarX, 6, 13),
            (Icon::Check, 1, 2),
            (Icon::Film, 8, 15),
            (Icon::House, 2, 14),
            (Icon::Lock, 2, 11),
            (Icon::Search, 2, 3),
            (Icon::Sparkles, 5, 19),
            (Icon::Tv, 2, 10),
            (Icon::Undo2, 2, 6),
            (Icon::User, 2, 7),
            (Icon::Ellipsis, 3, 6),
            (Icon::Play, 1, 3),
            (Icon::Plus, 2, 2),
            (Icon::RotateCcw, 2, 5),
            (Icon::RefreshCw, 4, 10),
            (Icon::SquarePlay, 2, 10),
            (Icon::Pencil, 2, 8),
            (Icon::ArrowLeftRight, 4, 6),
            (Icon::LogOut, 3, 8),
            (Icon::Smartphone, 2, 9),
            (Icon::Eye, 2, 6),
            (Icon::EyeOff, 4, 8),
            (Icon::Info, 3, 4),
            (Icon::GripVertical, 6, 12),
            (Icon::ChevronsUpDown, 2, 4),
            (Icon::Music, 3, 7),
            (Icon::BookHeadphones, 4, 16),
            (Icon::Layers, 3, 13),
            (Icon::History, 3, 7),
            (Icon::Inbox, 2, 15),
            (Icon::Settings, 2, 14),
            (Icon::Users, 4, 10),
            (Icon::UserPlus, 4, 9),
            (Icon::Bell, 2, 7),
            (Icon::BellOff, 4, 8),
            (Icon::Clock, 2, 4),
            (Icon::Download, 3, 8),
            (Icon::X, 2, 2),
        ] {
            let read = icon.figures();
            let count: usize = read.iter().map(|f| f.segments.len()).sum();
            assert_eq!((read.len(), count), (figures, segments), "{icon:?}");
            for figure in &read {
                let ends = figure.segments.iter().map(|segment| match *segment {
                    Segment::Line(to) | Segment::Cubic(_, _, to) | Segment::Arc { to, .. } => to,
                });
                for p in ends.chain([figure.start]) {
                    assert!((1.0..=23.0).contains(&p.x), "{icon:?} {p:?}");
                    assert!((1.0..=23.0).contains(&p.y), "{icon:?} {p:?}");
                }
            }
        }
    }

    #[test]
    fn glyphs_read_as_closed_figures() {
        for (glyph, figures) in [
            (Glyph::Sort, 2),
            (Glyph::Filter, 3),
            (Glyph::Clear, 3),
            (Glyph::Arrow, 1),
            (Glyph::Caret, 1),
        ] {
            let read = glyph.figures();
            assert_eq!(read.len(), figures, "{glyph:?}");
            assert!(
                read.iter()
                    .all(|figure| figure.closed && !figure.segments.is_empty())
            );
        }
    }
}
