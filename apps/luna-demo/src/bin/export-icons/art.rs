//! Ręcznie rysowane ikony aplikacji w stylu kafelków Luny.
//!
//! Używane wyłącznie przez generator pakietu freedesktop (`export-icons`).
//! Nie powiększają publicznego enuma [`libluna_widgets::IconName`], ale trafiają
//! do `assets/icons/Luna-Icons` pod nazwami z plików `.desktop`, więc launcher
//! i taskbar rozpoznają je bez zmian w kodzie aplikacji.

use libluna_core::{Color, Point, Rect};
use libluna_render::Scene;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

/// Ciepła biel glifów — spójna z `ICON_GLYPH` w `libluna-widgets`.
const GLYPH: Color = rgb(0xFF, 0xFD, 0xF8);

const CHROME_RED: Color = rgb(0xEA, 0x43, 0x35);
const CHROME_YELLOW: Color = rgb(0xFB, 0xBC, 0x05);
const CHROME_GREEN: Color = rgb(0x34, 0xA8, 0x53);
const CHROME_BLUE: Color = rgb(0x42, 0x85, 0xF4);

/// Trzy odcienie jednej rodziny (wypełnienie, rozjaśnienie, kontur).
#[derive(Clone, Copy)]
struct Palette {
    base: Color,
    soft: Color,
    ink: Color,
}

const BUTTER: Palette = Palette {
    base: rgb(0xF4, 0xBC, 0x3F),
    soft: rgb(0xFF, 0xE9, 0xA8),
    ink: rgb(0x8F, 0x5B, 0x10),
};
const PEACH: Palette = Palette {
    base: rgb(0xF7, 0xA1, 0x72),
    soft: rgb(0xFF, 0xDF, 0xC9),
    ink: rgb(0xA5, 0x4B, 0x1E),
};
const ROSE: Palette = Palette {
    base: rgb(0xF4, 0x7F, 0xA1),
    soft: rgb(0xFF, 0xD5, 0xE1),
    ink: rgb(0xA8, 0x34, 0x5B),
};
const LILAC: Palette = Palette {
    base: rgb(0xAD, 0x8B, 0xF0),
    soft: rgb(0xE6, 0xDA, 0xFF),
    ink: rgb(0x5C, 0x37, 0xAE),
};
const SKY: Palette = Palette {
    base: rgb(0x6F, 0xBB, 0xF2),
    soft: rgb(0xD6, 0xED, 0xFF),
    ink: rgb(0x27, 0x65, 0xA0),
};
const MINT: Palette = Palette {
    base: rgb(0x4F, 0xCE, 0xB9),
    soft: rgb(0xD0, 0xF6, 0xEF),
    ink: rgb(0x16, 0x7A, 0x6B),
};
const PERIWINKLE: Palette = Palette {
    base: rgb(0x96, 0xAF, 0xEC),
    soft: rgb(0xE1, 0xE9, 0xFF),
    ink: rgb(0x41, 0x58, 0x99),
};
const INDIGO: Palette = Palette {
    base: rgb(0x6C, 0x7C, 0xE6),
    soft: rgb(0xDD, 0xE2, 0xFF),
    ink: rgb(0x33, 0x3C, 0x9C),
};
const SLATE: Palette = Palette {
    base: rgb(0x5B, 0x65, 0x7A),
    soft: rgb(0xD8, 0xDE, 0xE9),
    ink: rgb(0x2F, 0x36, 0x44),
};
const CHARCOAL: Palette = Palette {
    base: rgb(0x3F, 0x45, 0x54),
    soft: rgb(0xC8, 0xCE, 0xDB),
    ink: rgb(0x20, 0x24, 0x2E),
};
const GREEN: Palette = Palette {
    base: rgb(0x49, 0xBA, 0x6B),
    soft: rgb(0xD5, 0xF4, 0xDF),
    ink: rgb(0x1D, 0x76, 0x3A),
};
const RED: Palette = Palette {
    base: rgb(0xEF, 0x6B, 0x63),
    soft: rgb(0xFF, 0xD8, 0xD5),
    ink: rgb(0xA0, 0x2A, 0x24),
};
const ORANGE: Palette = Palette {
    base: rgb(0xF5, 0x8A, 0x3A),
    soft: rgb(0xFF, 0xE0, 0xC2),
    ink: rgb(0xA4, 0x4A, 0x10),
};
const SNOW: Palette = Palette {
    base: rgb(0xF2, 0xF5, 0xFC),
    soft: rgb(0xFF, 0xFF, 0xFF),
    ink: rgb(0x5B, 0x64, 0x78),
};

/// Identyfikator rodziny kolorów kafelka.
#[derive(Clone, Copy)]
pub enum Hue {
    Butter,
    Peach,
    Rose,
    Lilac,
    Sky,
    Mint,
    Periwinkle,
    Indigo,
    Slate,
    Charcoal,
    Green,
    Red,
    Orange,
}

impl Hue {
    fn palette(self) -> Palette {
        match self {
            Hue::Butter => BUTTER,
            Hue::Peach => PEACH,
            Hue::Rose => ROSE,
            Hue::Lilac => LILAC,
            Hue::Sky => SKY,
            Hue::Mint => MINT,
            Hue::Periwinkle => PERIWINKLE,
            Hue::Indigo => INDIGO,
            Hue::Slate => SLATE,
            Hue::Charcoal => CHARCOAL,
            Hue::Green => GREEN,
            Hue::Red => RED,
            Hue::Orange => ORANGE,
        }
    }
}

#[derive(Clone, Copy)]
pub enum TermStyle {
    Prompt,
    Cat,
    Grid,
    Split,
    Ghost,
}

#[derive(Clone, Copy)]
pub enum PageKind {
    Doc,
    Grid,
    Slide,
    Shapes,
    Book,
    Notepad,
    Bookmark,
}

/// Rysunek ikony aplikacji (kafelek + glif).
#[derive(Clone, Copy)]
pub enum Badge {
    Fox { palette: Hue },
    Chrome,
    Chromium { palette: Hue },
    Tor,
    Globe { palette: Hue },
    Monogram { palette: Hue, letter: char },
    Terminal { palette: Hue, style: TermStyle },
    Vscode { palette: Hue },
    Zed,
    Sublime,
    Neovim,
    Arduino,
    Feather { palette: Hue },
    Fish { palette: Hue },
    Blocks { palette: Hue },
    Krita,
    Folder { palette: Hue },
    Note { palette: Hue },
    Play { palette: Hue },
    Image { palette: Hue },
    Camera { palette: Hue },
    Scissors { palette: Hue },
    Vlc,
    Spotify,
    Page { palette: Hue, kind: PageKind },
    LibreOffice,
    Envelope { palette: Hue },
    Chat { palette: Hue },
    Telegram,
    Discord,
    Signal,
    Whatsapp,
    Element,
    Thunderbird,
    Hash { palette: Hue },
    People { palette: Hue },
    Speaker { palette: Hue },
    Bluetooth { palette: Hue },
    Printer { palette: Hue },
    Key { palette: Hue },
    Disk { palette: Hue },
    Chip { palette: Hue },
    Bars { palette: Hue },
    Sparkle { palette: Hue },
    Flame { palette: Hue },
    Record { palette: Hue },
    Monitor { palette: Hue },
    Server { palette: Hue },
    Cube { palette: Hue },
    Sun { palette: Hue },
    Disc { palette: Hue },
    Transfer { palette: Hue },
    Waves { palette: Hue },
    Steam,
    Train { palette: Hue },
    Penguin { palette: Hue },
    Bomb { palette: Hue },
    Gamepad { palette: Hue },
    Pawn { palette: Hue },
    Tentacle { palette: Hue },
    Branch { palette: Hue },
    Gimp,
    Inkscape,
    Obs,
    Blender,
}

/// Rysuje ikonę `badge` w kwadracie `size × size` (siatka 24×24).
pub fn paint_badge(scene: &mut Scene, badge: Badge, size: f64) {
    let mut p = P::new(scene, size);
    match badge {
        Badge::Fox { palette } => fox(&mut p, palette.palette()),
        Badge::Chrome => chrome(&mut p),
        Badge::Chromium { palette } => chromium(&mut p, palette.palette()),
        Badge::Tor => tor(&mut p),
        Badge::Globe { palette } => globe(&mut p, palette.palette()),
        Badge::Monogram { palette, letter } => {
            p.tile(palette.palette());
            p.monogram(letter, GLYPH);
        }
        Badge::Terminal { palette, style } => terminal(&mut p, palette.palette(), style),
        Badge::Vscode { palette } => vscode(&mut p, palette.palette()),
        Badge::Zed => zed(&mut p),
        Badge::Sublime => sublime(&mut p),
        Badge::Neovim => neovim(&mut p),
        Badge::Arduino => arduino(&mut p),
        Badge::Feather { palette } => feather(&mut p, palette.palette()),
        Badge::Fish { palette } => fish(&mut p, palette.palette()),
        Badge::Blocks { palette } => blocks(&mut p, palette.palette()),
        Badge::Krita => krita(&mut p),
        Badge::Folder { palette } => {
            p.tile(palette.palette());
            folder_glyph(&mut p);
        }
        Badge::Note { palette } => note(&mut p, palette.palette()),
        Badge::Play { palette } => play(&mut p, palette.palette()),
        Badge::Image { palette } => image(&mut p, palette.palette()),
        Badge::Camera { palette } => camera(&mut p, palette.palette()),
        Badge::Scissors { palette } => scissors(&mut p, palette.palette()),
        Badge::Vlc => vlc(&mut p),
        Badge::Spotify => spotify(&mut p),
        Badge::Page { palette, kind } => page(&mut p, palette.palette(), kind),
        Badge::LibreOffice => libreoffice(&mut p),
        Badge::Envelope { palette } => envelope(&mut p, palette.palette()),
        Badge::Chat { palette } => chat(&mut p, palette.palette()),
        Badge::Telegram => telegram(&mut p),
        Badge::Discord => discord(&mut p),
        Badge::Signal => signal(&mut p),
        Badge::Whatsapp => whatsapp(&mut p),
        Badge::Element => element(&mut p),
        Badge::Thunderbird => thunderbird(&mut p),
        Badge::Hash { palette } => hash(&mut p, palette.palette()),
        Badge::People { palette } => people(&mut p, palette.palette()),
        Badge::Speaker { palette } => speaker(&mut p, palette.palette()),
        Badge::Bluetooth { palette } => bluetooth(&mut p, palette.palette()),
        Badge::Printer { palette } => printer(&mut p, palette.palette()),
        Badge::Key { palette } => key(&mut p, palette.palette()),
        Badge::Disk { palette } => disk(&mut p, palette.palette()),
        Badge::Chip { palette } => chip(&mut p, palette.palette()),
        Badge::Bars { palette } => bars(&mut p, palette.palette()),
        Badge::Sparkle { palette } => sparkle(&mut p, palette.palette()),
        Badge::Flame { palette } => flame(&mut p, palette.palette()),
        Badge::Record { palette } => record(&mut p, palette.palette()),
        Badge::Monitor { palette } => monitor(&mut p, palette.palette()),
        Badge::Server { palette } => server(&mut p, palette.palette()),
        Badge::Cube { palette } => cube(&mut p, palette.palette()),
        Badge::Sun { palette } => sun(&mut p, palette.palette()),
        Badge::Disc { palette } => disc(&mut p, palette.palette()),
        Badge::Transfer { palette } => transfer(&mut p, palette.palette()),
        Badge::Waves { palette } => waves(&mut p, palette.palette()),
        Badge::Steam => steam(&mut p),
        Badge::Train { palette } => train(&mut p, palette.palette()),
        Badge::Penguin { palette } => penguin(&mut p, palette.palette()),
        Badge::Bomb { palette } => bomb(&mut p, palette.palette()),
        Badge::Gamepad { palette } => gamepad(&mut p, palette.palette()),
        Badge::Pawn { palette } => pawn(&mut p, palette.palette()),
        Badge::Tentacle { palette } => tentacle(&mut p, palette.palette()),
        Badge::Branch { palette } => branch(&mut p, palette.palette()),
        Badge::Gimp => gimp(&mut p),
        Badge::Inkscape => inkscape(&mut p),
        Badge::Obs => obs(&mut p),
        Badge::Blender => blender(&mut p),
    }
}

/// Prosty rysownik w siatce 24×24 przeskalowanej do `size`.
struct P<'a> {
    scene: &'a mut Scene,
    s: f64,
}

impl<'a> P<'a> {
    fn new(scene: &'a mut Scene, size: f64) -> Self {
        Self {
            scene,
            s: size / 24.0,
        }
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, color: Color) {
        self.scene.fill_rounded_rect(
            Rect::from_xywh(x * self.s, y * self.s, w * self.s, h * self.s),
            r * self.s,
            color,
        );
    }

    fn circle(&mut self, x: f64, y: f64, r: f64, color: Color) {
        self.scene
            .fill_circle(Point::new(x * self.s, y * self.s), r * self.s, color);
    }

    fn ring(&mut self, x: f64, y: f64, r: f64, width: f64, color: Color) {
        self.scene.stroke_circle(
            Point::new(x * self.s, y * self.s),
            r * self.s,
            width * self.s,
            color,
        );
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, width: f64, color: Color) {
        self.scene.stroke_line(
            Point::new(x0 * self.s, y0 * self.s),
            Point::new(x1 * self.s, y1 * self.s),
            width * self.s,
            color,
        );
    }

    fn poly(&mut self, points: &[(f64, f64)], color: Color) {
        let points: Vec<Point> = points
            .iter()
            .map(|&(x, y)| Point::new(x * self.s, y * self.s))
            .collect();
        self.scene.fill_polygon(&points, color);
    }

    fn stroke(&mut self, points: &[(f64, f64)], width: f64, color: Color) {
        let points: Vec<Point> = points
            .iter()
            .map(|&(x, y)| Point::new(x * self.s, y * self.s))
            .collect();
        self.scene.stroke_polyline(&points, width * self.s, color);
    }

    fn arc(
        &mut self,
        x: f64,
        y: f64,
        r: f64,
        a0: f64,
        a1: f64,
        segs: usize,
        width: f64,
        color: Color,
    ) {
        let s = self.s;
        let points: Vec<Point> = (0..=segs)
            .map(|i| {
                let t = a0 + (a1 - a0) * i as f64 / segs as f64;
                let a = t.to_radians();
                Point::new((x + r * a.cos()) * s, (y + r * a.sin()) * s)
            })
            .collect();
        self.scene.stroke_polyline(&points, width * s, color);
    }

    fn star(&mut self, x: f64, y: f64, outer: f64, inner: f64, tips: usize, color: Color) {
        let points: Vec<(f64, f64)> = (0..tips * 2)
            .map(|i| {
                let a = (-90.0 + i as f64 * 180.0 / tips as f64).to_radians();
                let r = if i % 2 == 0 { outer } else { inner };
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        self.poly(&points, color);
    }

    fn sparkle(&mut self, x: f64, y: f64, outer: f64, inner: f64, color: Color) {
        self.star(x, y, outer, inner, 4, color);
    }

    /// Zaokrąglony kafelek aplikacji: nasycona baza, połysk i cień.
    fn tile(&mut self, palette: Palette) {
        self.rect(2.4, 2.4, 19.2, 19.2, 5.6, palette.base);
        self.rect(4.8, 3.2, 14.4, 5.6, 3.4, Color::WHITE.with_alpha(0.16));
        self.rect(4.0, 19.2, 16.0, 1.2, 0.6, palette.ink.with_alpha(0.10));
    }

    /// Prosty monogram (litery rysowane kreską, bez zależności od fontów).
    fn monogram(&mut self, letter: char, color: Color) {
        let w = 2.4;
        match letter {
            'A' => {
                self.stroke(&[(7.2, 18.0), (12.0, 6.0), (16.8, 18.0)], w, color);
                self.line(9.2, 14.0, 14.8, 14.0, w, color);
            }
            'B' => {
                self.line(8.4, 6.0, 8.4, 18.0, w, color);
                self.stroke(
                    &[
                        (8.4, 6.0),
                        (13.6, 6.4),
                        (15.4, 8.0),
                        (15.2, 10.4),
                        (13.2, 11.8),
                        (8.4, 11.8),
                    ],
                    w,
                    color,
                );
                self.stroke(
                    &[
                        (8.4, 11.8),
                        (14.2, 12.2),
                        (16.0, 13.8),
                        (15.8, 16.2),
                        (13.8, 17.8),
                        (8.4, 18.0),
                    ],
                    w,
                    color,
                );
            }
            'C' => self.arc(12.0, 12.0, 5.6, 42.0, 318.0, 18, w, color),
            'D' => {
                self.line(8.4, 6.0, 8.4, 18.0, w, color);
                self.stroke(
                    &[
                        (8.4, 6.0),
                        (12.2, 6.2),
                        (15.0, 8.0),
                        (16.2, 12.0),
                        (15.0, 16.0),
                        (12.2, 17.8),
                        (8.4, 18.0),
                    ],
                    w,
                    color,
                );
            }
            'E' => {
                self.line(8.6, 6.0, 8.6, 18.0, w, color);
                self.line(8.6, 6.0, 16.2, 6.0, w, color);
                self.line(8.6, 12.0, 14.6, 12.0, w, color);
                self.line(8.6, 18.0, 16.2, 18.0, w, color);
            }
            'F' => {
                self.line(8.6, 6.0, 8.6, 18.0, w, color);
                self.line(8.6, 6.0, 16.2, 6.0, w, color);
                self.line(8.6, 12.0, 14.6, 12.0, w, color);
            }
            'G' => {
                self.arc(12.0, 12.0, 5.6, 40.0, 335.0, 20, w, color);
                self.line(12.0, 12.0, 17.2, 12.0, w, color);
            }
            'H' => {
                self.line(8.2, 6.0, 8.2, 18.0, w, color);
                self.line(15.8, 6.0, 15.8, 18.0, w, color);
                self.line(8.2, 12.0, 15.8, 12.0, w, color);
            }
            'I' => self.line(12.0, 6.0, 12.0, 18.0, w, color),
            'K' => {
                self.line(8.2, 6.0, 8.2, 18.0, w, color);
                self.line(15.8, 6.0, 8.6, 12.4, w, color);
                self.line(11.0, 10.6, 16.0, 18.0, w, color);
            }
            'L' => {
                self.line(8.6, 6.0, 8.6, 18.0, w, color);
                self.line(8.6, 18.0, 16.2, 18.0, w, color);
            }
            'M' => self.stroke(
                &[
                    (7.4, 18.0),
                    (7.4, 6.0),
                    (12.0, 12.8),
                    (16.6, 6.0),
                    (16.6, 18.0),
                ],
                w,
                color,
            ),
            'N' => self.stroke(
                &[(8.2, 18.0), (8.2, 6.0), (15.8, 18.0), (15.8, 6.0)],
                w,
                color,
            ),
            'O' => self.ring(12.0, 12.0, 5.2, w, color),
            'P' => {
                self.line(8.4, 6.0, 8.4, 18.0, w, color);
                self.stroke(
                    &[
                        (8.4, 6.0),
                        (13.4, 6.2),
                        (15.4, 7.8),
                        (15.4, 10.4),
                        (13.4, 12.0),
                        (8.4, 12.0),
                    ],
                    w,
                    color,
                );
            }
            'Q' => {
                self.ring(12.0, 11.6, 5.0, w, color);
                self.line(14.4, 14.4, 17.2, 17.6, w, color);
            }
            'S' => self.stroke(
                &[
                    (16.0, 7.6),
                    (13.6, 6.0),
                    (10.4, 6.2),
                    (8.4, 7.8),
                    (8.4, 9.8),
                    (10.2, 11.0),
                    (13.8, 11.8),
                    (15.8, 13.2),
                    (16.0, 15.2),
                    (14.0, 17.6),
                    (10.4, 17.8),
                    (8.0, 16.2),
                ],
                w,
                color,
            ),
            'T' => {
                self.line(6.8, 6.0, 17.2, 6.0, w, color);
                self.line(12.0, 6.0, 12.0, 18.0, w, color);
            }
            'U' => self.stroke(
                &[
                    (8.2, 6.0),
                    (8.2, 14.4),
                    (9.6, 17.2),
                    (12.0, 18.0),
                    (14.4, 17.2),
                    (15.8, 14.4),
                    (15.8, 6.0),
                ],
                w,
                color,
            ),
            'V' => self.stroke(&[(7.4, 6.0), (12.0, 18.0), (16.6, 6.0)], w, color),
            'W' => self.stroke(
                &[
                    (6.4, 6.0),
                    (9.0, 18.0),
                    (12.0, 9.4),
                    (15.0, 18.0),
                    (17.6, 6.0),
                ],
                w,
                color,
            ),
            'X' => {
                self.line(7.6, 6.0, 16.4, 18.0, w, color);
                self.line(16.4, 6.0, 7.6, 18.0, w, color);
            }
            'Y' => {
                self.stroke(&[(7.4, 6.0), (12.0, 12.4), (16.6, 6.0)], w, color);
                self.line(12.0, 12.4, 12.0, 18.0, w, color);
            }
            'Z' => self.stroke(
                &[(7.4, 6.0), (16.6, 6.0), (7.4, 18.0), (16.6, 18.0)],
                w,
                color,
            ),
            'e' => {
                self.arc(12.0, 12.0, 4.8, 0.0, 318.0, 18, w, color);
                self.line(9.2, 12.0, 16.4, 12.0, w, color);
            }
            _ => {}
        }
    }
}

fn folder_glyph(p: &mut P) {
    p.rect(6.2, 6.9, 6.2, 3.2, 1.6, GLYPH);
    p.rect(5.0, 8.8, 14.0, 7.8, 2.4, GLYPH);
}

fn fox(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.poly(
        &[
            (6.6, 8.4),
            (8.8, 4.6),
            (10.9, 6.8),
            (13.1, 6.8),
            (15.2, 4.6),
            (17.4, 8.4),
            (16.6, 12.8),
            (12.0, 19.4),
            (7.4, 12.8),
        ],
        GLYPH,
    );
    p.circle(9.9, 11.3, 0.95, pal.ink);
    p.circle(14.1, 11.3, 0.95, pal.ink);
    p.poly(&[(11.0, 14.4), (13.0, 14.4), (12.0, 16.1)], pal.ink);
}

fn chrome(p: &mut P) {
    p.tile(SNOW);
    let w = 2.6;
    p.arc(12.0, 12.0, 4.8, -148.0, -32.0, 16, w, CHROME_RED);
    p.arc(12.0, 12.0, 4.8, -24.0, 88.0, 16, w, CHROME_YELLOW);
    p.arc(12.0, 12.0, 4.8, 96.0, 204.0, 16, w, CHROME_GREEN);
    p.circle(12.0, 12.0, 2.4, CHROME_BLUE);
}

fn chromium(p: &mut P, pal: Palette) {
    p.tile(pal);
    let w = 2.4;
    p.arc(12.0, 12.0, 4.8, -148.0, -32.0, 16, w, GLYPH);
    p.arc(12.0, 12.0, 4.8, -24.0, 88.0, 16, w, pal.soft);
    p.arc(12.0, 12.0, 4.8, 96.0, 204.0, 16, w, GLYPH);
    p.circle(12.0, 12.0, 2.4, GLYPH);
}

fn tor(p: &mut P) {
    p.tile(LILAC);
    p.poly(&[(11.0, 8.2), (8.8, 4.8), (12.0, 6.2)], GREEN.base);
    p.poly(&[(13.0, 8.2), (15.2, 4.8), (12.0, 6.2)], GREEN.base);
    p.circle(12.0, 13.0, 4.6, GLYPH);
    p.rect(10.8, 7.6, 2.4, 2.8, 1.0, GLYPH);
    p.arc(12.0, 13.0, 3.0, 60.0, 120.0, 10, 0.8, LILAC.base);
}

fn globe(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(12.0, 12.0, 5.8, GLYPH);
    p.poly(
        &[
            (7.9, 9.4),
            (9.0, 8.4),
            (10.4, 8.6),
            (11.0, 9.6),
            (10.4, 10.8),
            (9.2, 11.2),
            (8.2, 10.6),
        ],
        pal.base,
    );
    p.poly(
        &[
            (12.6, 13.0),
            (13.8, 12.2),
            (15.2, 12.4),
            (16.0, 13.4),
            (15.8, 14.8),
            (16.4, 15.6),
            (15.2, 16.4),
            (13.6, 16.0),
            (12.8, 15.0),
        ],
        pal.base,
    );
}

fn terminal(p: &mut P, pal: Palette, style: TermStyle) {
    p.tile(pal);
    match style {
        TermStyle::Prompt => {
            p.rect(5.4, 6.8, 13.2, 10.6, 2.4, GLYPH);
            p.stroke(&[(8.1, 10.4), (10.2, 12.1), (8.1, 13.8)], 1.9, pal.ink);
            p.line(11.8, 13.9, 15.0, 13.9, 1.9, pal.ink);
        }
        TermStyle::Cat => {
            p.poly(&[(7.0, 9.8), (7.8, 5.6), (10.4, 8.0)], GLYPH);
            p.poly(&[(13.6, 8.0), (16.2, 5.6), (17.0, 9.8)], GLYPH);
            p.rect(5.8, 7.8, 12.4, 9.8, 2.4, GLYPH);
            p.stroke(&[(8.4, 10.8), (10.2, 12.4), (8.4, 14.0)], 1.8, pal.ink);
            p.line(11.8, 14.0, 14.8, 14.0, 1.8, pal.ink);
        }
        TermStyle::Grid => {
            for (x, y) in [(5.0, 5.8), (12.0, 5.8), (5.0, 12.4), (12.0, 12.4)] {
                p.rect(x, y, 7.0, 6.0, 1.6, GLYPH);
            }
            p.stroke(&[(6.4, 8.2), (7.6, 9.2), (6.4, 10.2)], 1.1, pal.ink);
            p.line(8.6, 10.2, 10.2, 10.2, 1.1, pal.ink);
            p.stroke(&[(13.4, 8.2), (14.6, 9.2), (13.4, 10.2)], 1.1, pal.ink);
            p.stroke(&[(6.4, 14.8), (7.6, 15.8), (6.4, 16.8)], 1.1, pal.ink);
            p.stroke(&[(13.4, 14.8), (14.6, 15.8), (13.4, 16.8)], 1.1, pal.ink);
        }
        TermStyle::Split => {
            p.rect(5.2, 6.6, 6.0, 10.8, 1.8, GLYPH);
            p.rect(12.8, 6.6, 6.0, 10.8, 1.8, GLYPH);
            p.stroke(&[(7.0, 10.2), (8.2, 11.2), (7.0, 12.2)], 1.2, pal.ink);
            p.line(7.0, 14.0, 9.4, 14.0, 1.2, pal.ink);
        }
        TermStyle::Ghost => {
            p.rect(7.0, 5.6, 10.0, 12.0, 4.6, GLYPH);
            p.circle(8.8, 18.2, 1.5, pal.base);
            p.circle(12.0, 18.2, 1.5, pal.base);
            p.circle(15.2, 18.2, 1.5, pal.base);
            p.circle(10.0, 10.8, 1.0, pal.ink);
            p.circle(14.0, 10.8, 1.0, pal.ink);
        }
    }
}

fn vscode(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.poly(
        &[
            (16.8, 4.2),
            (20.4, 6.4),
            (20.4, 17.6),
            (16.8, 19.8),
            (8.4, 13.4),
            (4.0, 16.4),
            (4.0, 7.6),
            (8.4, 10.6),
        ],
        GLYPH,
    );
}

fn zed(p: &mut P) {
    p.tile(CHARCOAL);
    p.stroke(&[(9.2, 7.2), (5.6, 12.0), (9.2, 16.8)], 2.4, LILAC.soft);
    p.stroke(&[(14.8, 7.2), (18.4, 12.0), (14.8, 16.8)], 2.4, LILAC.soft);
    p.line(13.0, 5.0, 10.8, 19.0, 2.4, ROSE.base);
}

fn sublime(p: &mut P) {
    p.tile(CHARCOAL);
    p.monogram('S', BUTTER.base);
}

fn neovim(p: &mut P) {
    p.tile(GREEN);
    p.monogram('N', GLYPH);
}

fn arduino(p: &mut P) {
    p.tile(MINT);
    p.ring(9.0, 12.0, 2.7, 2.0, GLYPH);
    p.ring(15.0, 12.0, 2.7, 2.0, GLYPH);
    p.line(8.1, 12.0, 9.9, 12.0, 1.3, GLYPH);
    p.line(9.0, 11.1, 9.0, 12.9, 1.3, GLYPH);
    p.line(14.1, 12.0, 15.9, 12.0, 1.3, GLYPH);
}

fn feather(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.poly(
        &[
            (17.0, 4.8),
            (18.4, 6.2),
            (16.6, 10.4),
            (13.4, 14.2),
            (8.6, 17.8),
            (5.8, 18.8),
            (6.8, 15.8),
            (10.2, 11.0),
            (13.8, 7.2),
        ],
        GLYPH,
    );
    p.line(7.6, 18.0, 15.8, 8.2, 0.9, pal.base);
}

fn fish(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(10.8, 12.0, 3.9, GLYPH);
    p.poly(
        &[(13.6, 12.0), (18.4, 8.6), (17.4, 12.0), (18.4, 15.4)],
        GLYPH,
    );
    p.poly(&[(10.4, 8.4), (12.2, 6.4), (13.0, 9.0)], GLYPH);
    p.circle(9.2, 10.8, 0.8, pal.ink);
}

fn blocks(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(5.8, 5.8, 5.6, 5.6, 1.4, GLYPH);
    p.rect(12.6, 5.8, 5.6, 5.6, 1.4, BUTTER.base);
    p.rect(5.8, 12.6, 5.6, 5.6, 1.4, GLYPH);
    p.rect(12.6, 12.6, 5.6, 5.6, 1.4, GLYPH);
}

fn krita(p: &mut P) {
    p.tile(SKY);
    p.monogram('K', GLYPH);
    p.circle(16.8, 7.2, 1.3, BUTTER.base);
}

fn note(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(9.4, 16.8, 2.6, GLYPH);
    p.line(11.7, 16.7, 11.7, 6.8, 1.9, GLYPH);
    p.poly(
        &[(11.7, 6.8), (17.4, 8.5), (17.4, 11.2), (11.7, 9.5)],
        GLYPH,
    );
}

fn play(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.poly(&[(9.4, 7.2), (17.4, 12.0), (9.4, 16.8)], GLYPH);
}

fn image(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(5.4, 6.4, 13.2, 11.2, 1.8, GLYPH);
    p.circle(9.2, 10.2, 1.6, BUTTER.base);
    p.poly(
        &[
            (6.8, 16.4),
            (10.6, 11.8),
            (13.4, 14.6),
            (15.4, 12.6),
            (17.2, 16.4),
        ],
        pal.base,
    );
}

fn camera(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(9.0, 5.4, 6.0, 3.4, 1.0, GLYPH);
    p.rect(4.4, 7.6, 15.2, 9.8, 2.4, GLYPH);
    p.circle(12.0, 12.5, 3.0, pal.base);
    p.circle(12.0, 12.5, 1.5, GLYPH);
    p.circle(16.4, 9.6, 0.85, BUTTER.base);
}

fn scissors(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.ring(8.6, 15.4, 2.0, 1.6, GLYPH);
    p.ring(8.6, 8.6, 2.0, 1.6, GLYPH);
    p.line(10.2, 14.4, 17.2, 8.4, 1.7, GLYPH);
    p.line(10.2, 9.6, 17.2, 15.6, 1.7, GLYPH);
}

fn vlc(p: &mut P) {
    p.tile(ORANGE);
    p.poly(
        &[(10.6, 4.8), (13.4, 4.8), (16.2, 18.2), (7.8, 18.2)],
        GLYPH,
    );
    p.line(9.7, 11.0, 14.3, 11.0, 1.5, ORANGE.base);
    p.line(8.9, 14.6, 15.1, 14.6, 1.5, ORANGE.base);
}

fn spotify(p: &mut P) {
    p.tile(GREEN);
    p.arc(12.0, 15.4, 7.6, 222.0, 318.0, 16, 1.9, GLYPH);
    p.arc(12.0, 15.0, 5.8, 222.0, 318.0, 14, 1.8, GLYPH);
    p.arc(12.0, 14.6, 4.0, 222.0, 318.0, 12, 1.7, GLYPH);
}

fn page(p: &mut P, pal: Palette, kind: PageKind) {
    p.tile(pal);
    match kind {
        PageKind::Doc => {
            p.rect(7.2, 3.8, 9.6, 16.4, 1.8, GLYPH);
            p.poly(&[(12.4, 3.8), (16.8, 8.2), (12.4, 8.2)], pal.base);
            p.stroke(&[(12.4, 4.0), (12.4, 8.2), (16.6, 8.2)], 0.9, pal.ink);
            for y in [10.8, 13.4, 16.0] {
                p.line(9.4, y, 14.8, y, 1.1, pal.ink);
            }
        }
        PageKind::Grid => {
            p.rect(5.8, 5.4, 12.4, 13.2, 1.8, GLYPH);
            for y in [9.4, 12.6, 15.6] {
                p.line(5.8, y, 18.2, y, 1.1, pal.ink);
            }
            for x in [9.8, 13.4] {
                p.line(x, 5.4, x, 18.6, 1.1, pal.ink);
            }
        }
        PageKind::Slide => {
            p.rect(5.6, 6.0, 12.8, 9.8, 1.8, GLYPH);
            p.rect(8.4, 9.0, 2.0, 4.6, 0.4, pal.base);
            p.rect(11.8, 10.4, 2.0, 3.2, 0.4, pal.base);
            p.rect(15.0, 8.0, 2.0, 5.6, 0.4, pal.base);
            p.line(12.0, 16.2, 12.0, 18.4, 1.6, GLYPH);
            p.line(9.2, 19.0, 14.8, 19.0, 1.6, GLYPH);
        }
        PageKind::Shapes => {
            p.circle(9.2, 9.6, 2.8, GLYPH);
            p.rect(12.4, 11.8, 5.4, 5.4, 1.2, GLYPH);
            p.poly(&[(6.0, 17.0), (8.2, 12.8), (10.4, 17.0)], GLYPH);
        }
        PageKind::Book => {
            p.poly(&[(5.6, 7.0), (11.6, 8.2), (11.6, 18.2), (5.6, 17.0)], GLYPH);
            p.poly(
                &[(18.4, 7.0), (12.4, 8.2), (12.4, 18.2), (18.4, 17.0)],
                GLYPH,
            );
            for (y, dy) in [(10.8, 0.6), (13.0, 0.6), (15.2, 0.6)] {
                p.line(7.0, y, 10.6, y + dy, 0.9, pal.ink);
                p.line(13.4, y + dy, 17.0, y, 0.9, pal.ink);
            }
        }
        PageKind::Notepad => {
            p.rect(6.2, 5.2, 11.6, 13.6, 1.8, GLYPH);
            for x in [9.0, 12.0, 15.0] {
                p.circle(x, 6.4, 0.75, pal.base);
            }
            for y in [10.0, 12.8, 15.6] {
                p.line(8.4, y, 15.6, y, 1.2, pal.ink);
            }
        }
        PageKind::Bookmark => {
            p.rect(7.2, 3.8, 9.6, 16.4, 1.8, GLYPH);
            p.poly(
                &[
                    (12.8, 3.8),
                    (16.8, 3.8),
                    (16.8, 10.2),
                    (14.8, 8.8),
                    (12.8, 10.2),
                ],
                ROSE.base,
            );
            for y in [12.6, 15.2, 17.8] {
                p.line(9.2, y, 14.8, y, 1.1, pal.ink);
            }
        }
    }
}

fn libreoffice(p: &mut P) {
    p.tile(PERIWINKLE);
    p.rect(6.2, 4.0, 11.6, 16.0, 2.0, GLYPH);
    p.rect(8.2, 9.0, 3.2, 3.2, 0.8, BUTTER.base);
    p.rect(12.4, 9.0, 3.2, 3.2, 0.8, MINT.base);
    p.rect(8.2, 13.4, 3.2, 3.2, 0.8, ROSE.base);
    p.rect(12.4, 13.4, 3.2, 3.2, 0.8, SKY.base);
}

fn envelope(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(5.2, 7.4, 13.6, 9.4, 2.0, GLYPH);
    p.stroke(&[(6.0, 8.4), (12.0, 13.2), (18.0, 8.4)], 1.5, pal.ink);
}

fn chat(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(5.2, 6.6, 13.6, 9.8, 4.2, GLYPH);
    p.poly(&[(8.2, 16.0), (7.0, 19.8), (11.6, 16.0)], GLYPH);
    for x in [9.0, 12.0, 15.0] {
        p.circle(x, 11.5, 1.2, pal.ink);
    }
}

fn telegram(p: &mut P) {
    p.tile(SKY);
    p.poly(
        &[(4.6, 11.4), (19.4, 5.8), (16.2, 18.4), (11.6, 13.8)],
        GLYPH,
    );
    p.line(18.8, 6.4, 11.4, 13.2, 0.9, SKY.base);
}

fn discord(p: &mut P) {
    p.tile(INDIGO);
    p.rect(5.2, 8.0, 13.6, 9.2, 4.4, GLYPH);
    p.circle(9.4, 12.2, 1.25, INDIGO.ink);
    p.circle(14.6, 12.2, 1.25, INDIGO.ink);
}

fn signal(p: &mut P) {
    p.tile(SKY);
    p.rect(5.2, 6.6, 13.6, 9.8, 4.2, GLYPH);
    p.poly(&[(8.2, 16.0), (7.0, 19.8), (11.6, 16.0)], GLYPH);
    p.arc(12.0, 11.4, 2.2, 180.0, 360.0, 12, 1.5, SKY.ink);
    p.rect(9.8, 11.4, 4.4, 3.4, 1.1, SKY.ink);
}

fn whatsapp(p: &mut P) {
    p.tile(GREEN);
    p.ring(12.0, 12.0, 5.2, 2.0, GLYPH);
    p.poly(&[(7.4, 16.8), (5.8, 20.4), (10.6, 18.6)], GLYPH);
    p.arc(12.0, 12.6, 2.8, 205.0, 335.0, 10, 1.6, GLYPH);
}

fn element(p: &mut P) {
    p.tile(MINT);
    p.rect(5.2, 6.6, 13.6, 9.8, 4.2, GLYPH);
    p.poly(&[(8.2, 16.0), (7.0, 19.8), (11.6, 16.0)], GLYPH);
    p.poly(
        &[(12.0, 8.6), (14.8, 11.5), (12.0, 14.4), (9.2, 11.5)],
        MINT.base,
    );
}

fn thunderbird(p: &mut P) {
    p.tile(SKY);
    p.rect(5.0, 8.2, 14.0, 9.2, 2.0, GLYPH);
    p.stroke(&[(5.8, 9.2), (12.0, 13.8), (18.2, 9.2)], 1.4, SKY.ink);
    p.poly(&[(13.0, 5.0), (19.2, 5.4), (16.0, 9.4)], BUTTER.base);
}

fn hash(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.line(9.4, 6.4, 7.8, 17.6, 2.2, GLYPH);
    p.line(14.6, 6.4, 13.0, 17.6, 2.2, GLYPH);
    p.line(6.4, 9.8, 17.6, 9.8, 2.2, GLYPH);
    p.line(6.4, 14.2, 17.6, 14.2, 2.2, GLYPH);
}

fn people(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(14.6, 8.8, 2.6, GLYPH.with_alpha(0.62));
    p.rect(11.6, 12.6, 6.6, 4.8, 2.2, GLYPH.with_alpha(0.62));
    p.circle(9.8, 10.2, 3.0, GLYPH);
    p.rect(5.4, 14.4, 8.8, 5.2, 2.4, GLYPH);
}

fn speaker(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.poly(
        &[
            (6.2, 9.4),
            (9.4, 9.4),
            (13.0, 6.2),
            (13.0, 17.8),
            (9.4, 14.6),
            (6.2, 14.6),
        ],
        GLYPH,
    );
    for r in [2.6, 4.6] {
        p.arc(13.2, 12.0, r, -50.0, 50.0, 8, 1.7, GLYPH);
    }
}

fn bluetooth(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.stroke(
        &[
            (8.0, 7.4),
            (16.2, 16.6),
            (12.0, 21.0),
            (12.0, 3.0),
            (16.2, 7.4),
            (8.0, 16.6),
        ],
        2.3,
        GLYPH,
    );
}

fn printer(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(8.0, 4.4, 8.0, 4.4, 0.8, GLYPH);
    p.rect(4.4, 7.8, 15.2, 7.2, 2.0, GLYPH);
    p.line(7.0, 10.8, 17.0, 10.8, 1.0, pal.base);
    p.rect(7.4, 13.4, 9.2, 5.6, 0.8, GLYPH);
    p.line(9.0, 15.4, 15.0, 15.4, 0.9, pal.ink);
    p.line(9.0, 17.0, 15.0, 17.0, 0.9, pal.ink);
}

fn key(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.ring(8.2, 12.0, 2.4, 1.8, GLYPH);
    p.line(10.6, 12.0, 17.6, 12.0, 1.9, GLYPH);
    p.line(15.0, 12.0, 15.0, 14.4, 1.8, GLYPH);
    p.line(17.0, 12.0, 17.0, 14.0, 1.8, GLYPH);
}

fn disk(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(4.8, 7.4, 14.4, 6.6, 1.8, GLYPH);
    p.line(9.4, 7.6, 9.4, 13.8, 0.9, pal.base);
    p.line(14.6, 7.6, 14.6, 13.8, 0.9, pal.base);
    p.circle(16.8, 11.0, 0.7, pal.base);
    p.rect(4.8, 15.4, 14.4, 2.2, 1.0, GLYPH.with_alpha(0.55));
}

fn chip(p: &mut P, pal: Palette) {
    p.tile(pal);
    for y in [9.2, 12.0, 14.8] {
        p.line(5.0, y, 7.0, y, 1.3, GLYPH);
        p.line(17.0, y, 19.0, y, 1.3, GLYPH);
    }
    for x in [9.2, 12.0, 14.8] {
        p.line(x, 5.0, x, 7.0, 1.3, GLYPH);
        p.line(x, 17.0, x, 19.0, 1.3, GLYPH);
    }
    p.rect(7.0, 7.0, 10.0, 10.0, 1.9, GLYPH);
    p.circle(12.0, 10.0, 0.85, pal.ink);
    p.rect(11.3, 11.2, 1.4, 4.0, 0.7, pal.ink);
}

fn bars(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(6.4, 13.4, 3.0, 4.8, 1.0, GLYPH);
    p.rect(10.5, 9.4, 3.0, 8.8, 1.0, GLYPH);
    p.rect(14.6, 6.4, 3.0, 11.8, 1.0, GLYPH);
}

fn sparkle(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.sparkle(11.4, 12.8, 5.4, 1.8, GLYPH);
    p.sparkle(16.8, 7.2, 2.4, 0.8, GLYPH);
    p.circle(7.4, 18.2, 0.75, GLYPH);
}

fn flame(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.poly(
        &[
            (12.0, 4.6),
            (15.6, 9.4),
            (15.8, 13.8),
            (13.8, 17.4),
            (12.0, 18.6),
            (10.2, 17.4),
            (8.2, 13.8),
            (8.4, 9.4),
            (10.4, 7.8),
            (10.0, 10.4),
        ],
        GLYPH,
    );
    p.poly(
        &[
            (12.0, 11.4),
            (13.6, 14.2),
            (13.2, 16.4),
            (12.0, 17.4),
            (10.8, 16.4),
            (10.4, 14.2),
        ],
        pal.base,
    );
}

fn record(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.ring(12.0, 12.0, 5.4, 1.8, GLYPH);
    p.circle(12.0, 12.0, 3.0, GLYPH);
}

fn monitor(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(5.0, 5.8, 14.0, 9.6, 2.0, GLYPH);
    p.rect(6.4, 7.2, 11.2, 6.8, 1.2, pal.base);
    p.line(12.0, 15.6, 12.0, 18.0, 1.8, GLYPH);
    p.line(8.8, 18.8, 15.2, 18.8, 1.8, GLYPH);
}

fn server(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(5.2, 5.8, 13.6, 4.8, 1.5, GLYPH);
    p.rect(5.2, 12.4, 13.6, 4.8, 1.5, GLYPH);
    p.circle(7.6, 8.2, 0.8, pal.base);
    p.circle(7.6, 14.8, 0.8, pal.base);
    p.line(10.0, 8.2, 16.4, 8.2, 1.0, pal.base);
    p.line(10.0, 14.8, 16.4, 14.8, 1.0, pal.base);
}

fn cube(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.stroke(
        &[
            (12.0, 4.6),
            (18.6, 8.4),
            (18.6, 15.6),
            (12.0, 19.4),
            (5.4, 15.6),
            (5.4, 8.4),
            (12.0, 4.6),
        ],
        1.9,
        GLYPH,
    );
    p.line(12.0, 12.0, 12.0, 19.2, 1.7, GLYPH);
    p.line(12.0, 12.0, 18.4, 8.4, 1.7, GLYPH);
    p.line(12.0, 12.0, 5.6, 8.4, 1.7, GLYPH);
}

fn sun(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(12.0, 12.0, 3.5, GLYPH);
    for k in 0..8 {
        let a = (k as f64 * 45.0).to_radians();
        let (c, s) = (a.cos(), a.sin());
        p.line(
            12.0 + 5.4 * c,
            12.0 + 5.4 * s,
            12.0 + 7.6 * c,
            12.0 + 7.6 * s,
            1.9,
            GLYPH,
        );
    }
}

fn disc(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(12.0, 12.0, 5.5, GLYPH);
    p.circle(12.0, 12.0, 1.6, pal.base);
    p.arc(12.0, 12.0, 3.6, 200.0, 250.0, 8, 0.8, pal.base);
}

fn transfer(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.line(8.2, 16.8, 8.2, 8.4, 2.0, GLYPH);
    p.poly(&[(5.6, 10.8), (8.2, 6.4), (10.8, 10.8)], GLYPH);
    p.line(15.8, 7.2, 15.8, 15.6, 2.0, GLYPH);
    p.poly(&[(13.2, 13.2), (15.8, 17.6), (18.4, 13.2)], GLYPH);
}

fn waves(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.poly(&[(6.6, 15.6), (10.6, 6.2), (16.0, 13.6)], GLYPH);
    p.stroke(
        &[
            (6.0, 18.0),
            (9.0, 16.4),
            (12.0, 18.0),
            (15.0, 16.4),
            (18.0, 18.0),
        ],
        1.6,
        GLYPH,
    );
}

fn steam(p: &mut P) {
    p.tile(SLATE);
    p.ring(15.2, 9.4, 3.4, 1.8, GLYPH);
    p.circle(15.2, 9.4, 1.2, GLYPH);
    p.line(13.0, 11.4, 9.4, 13.8, 1.8, GLYPH);
    p.circle(8.2, 14.6, 1.9, GLYPH);
}

fn train(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(7.0, 5.8, 10.0, 11.6, 3.0, GLYPH);
    p.rect(9.0, 8.0, 6.0, 3.2, 1.0, pal.base);
    p.circle(10.0, 13.6, 0.8, pal.base);
    p.circle(14.0, 13.6, 0.8, pal.base);
    p.line(9.2, 17.8, 7.4, 19.8, 1.8, GLYPH);
    p.line(14.8, 17.8, 16.6, 19.8, 1.8, GLYPH);
}

fn penguin(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(7.6, 7.4, 8.8, 11.4, 4.4, GLYPH);
    p.circle(12.0, 7.6, 2.9, GLYPH);
    p.circle(11.0, 7.0, 0.55, pal.ink);
    p.circle(13.0, 7.0, 0.55, pal.ink);
    p.poly(&[(11.6, 8.2), (13.4, 8.6), (11.6, 9.2)], BUTTER.base);
    p.circle(9.8, 18.4, 1.3, BUTTER.base);
    p.circle(14.2, 18.4, 1.3, BUTTER.base);
}

fn bomb(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(11.6, 13.6, 4.2, GLYPH);
    p.stroke(&[(14.4, 10.4), (15.6, 8.4), (17.0, 7.4)], 1.7, GLYPH);
    p.sparkle(17.8, 6.6, 2.2, 0.8, BUTTER.base);
}

fn gamepad(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.rect(4.4, 8.6, 15.2, 9.0, 4.5, GLYPH);
    p.line(8.4, 11.4, 8.4, 15.0, 1.8, pal.ink);
    p.line(6.6, 13.2, 10.2, 13.2, 1.8, pal.ink);
    p.circle(15.0, 12.0, 1.3, pal.ink);
    p.circle(17.2, 14.2, 1.3, pal.ink);
}

fn pawn(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(12.0, 8.2, 2.3, GLYPH);
    p.poly(
        &[(10.2, 10.4), (13.8, 10.4), (15.6, 15.8), (8.4, 15.8)],
        GLYPH,
    );
    p.rect(7.6, 16.6, 8.8, 1.8, 0.8, GLYPH);
}

fn tentacle(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.circle(12.0, 9.0, 3.5, GLYPH);
    p.stroke(&[(9.8, 11.8), (8.2, 14.4), (8.8, 17.8)], 1.6, GLYPH);
    p.stroke(&[(11.2, 12.2), (10.6, 15.0), (11.4, 18.2)], 1.6, GLYPH);
    p.stroke(&[(12.8, 12.2), (13.4, 15.0), (12.6, 18.2)], 1.6, GLYPH);
    p.stroke(&[(14.2, 11.8), (15.8, 14.4), (15.2, 17.8)], 1.6, GLYPH);
    p.circle(10.8, 8.4, 0.7, pal.ink);
    p.circle(13.2, 8.4, 0.7, pal.ink);
}

fn branch(p: &mut P, pal: Palette) {
    p.tile(pal);
    p.line(8.8, 6.2, 8.8, 16.6, 2.0, GLYPH);
    p.stroke(&[(8.8, 12.6), (12.6, 12.6), (15.0, 10.4)], 2.0, GLYPH);
    p.circle(8.8, 6.4, 1.8, GLYPH);
    p.circle(8.8, 17.4, 1.8, GLYPH);
    p.circle(15.2, 9.8, 1.6, GLYPH);
}

fn gimp(p: &mut P) {
    p.tile(SLATE);
    p.line(16.6, 5.6, 11.4, 10.8, 2.2, GLYPH);
    p.poly(
        &[
            (10.6, 10.8),
            (13.0, 13.2),
            (8.4, 17.8),
            (5.8, 18.2),
            (6.2, 15.4),
        ],
        GLYPH,
    );
    p.circle(7.6, 18.8, 1.2, BUTTER.base);
}

fn inkscape(p: &mut P) {
    p.tile(INDIGO);
    p.poly(
        &[(12.0, 4.6), (17.8, 10.4), (12.0, 19.4), (6.2, 10.4)],
        GLYPH,
    );
    p.circle(12.0, 10.6, 1.5, INDIGO.base);
    p.line(12.0, 12.1, 12.0, 16.6, 1.0, INDIGO.base);
}

fn obs(p: &mut P) {
    p.tile(CHARCOAL);
    for (a0, a1) in [(-80.0, -12.0), (40.0, 108.0), (160.0, 228.0)] {
        p.arc(12.0, 12.0, 5.0, a0, a1, 12, 2.4, GLYPH);
    }
}

fn blender(p: &mut P) {
    p.tile(ORANGE);
    p.ring(11.2, 12.0, 4.4, 2.0, GLYPH);
    p.circle(11.2, 12.0, 1.5, GLYPH);
    p.line(14.6, 9.2, 18.8, 6.0, 2.0, GLYPH);
    p.line(14.6, 14.8, 18.8, 18.0, 2.0, GLYPH);
}
