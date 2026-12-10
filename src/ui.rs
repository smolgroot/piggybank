//! Styling for the human-facing commands (`help`, `stats`, `bill`, `init`, `reset`, errors).
//!
//! Agent-facing output (`hook`, `filter`, `show`, Markers) never comes through here: escapes would break
//! Lossless (ADR-0001) and cost the agent tokens. Without color, everything renders the same layout with
//! no escapes and no banner.

use std::fmt::Display;
use std::io::IsTerminal;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Rgb(u8, u8, u8);

/// Brand roles, from the logo and the VHS theme (docs/demo/theme.tape).
pub const ACCENT: Rgb = Rgb(0xee, 0x5f, 0x86);
pub const GOLD: Rgb = Rgb(0xff, 0xc9, 0x3c);
pub const CREAM: Rgb = Rgb(0xff, 0xf4, 0xc4);
pub const DIM: Rgb = Rgb(0xa8, 0x7a, 0x45);
pub const ERROR: Rgb = ACCENT;
pub const WARN: Rgb = GOLD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Depth {
    Ansi16,
    Xterm256,
    True,
}

/// What one output stream can show, decided once per process.
pub struct Term {
    depth: Option<Depth>,
    width: usize,
}

fn env_set(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

impl Term {
    fn detect(is_tty: bool) -> Term {
        Term::detect_with(is_tty, env_set)
    }

    /// `detect`, reading the environment through `var` (unset and empty are both `None`).
    fn detect_with(is_tty: bool, var: impl Fn(&str) -> Option<String>) -> Term {
        let term = var("TERM").unwrap_or_default();
        let on = if var("NO_COLOR").is_some() {
            false
        } else if var("CLICOLOR_FORCE").is_some_and(|v| v != "0") {
            true
        } else {
            // TERM=dumb asks for no escapes. Legacy Windows consoles print escapes raw; only VT-capable
            // terminals get color.
            is_tty
                && term != "dumb"
                && (!cfg!(windows) || ["WT_SESSION", "TERM", "TERM_PROGRAM"].iter().any(|v| var(v).is_some()))
        };
        let depth = on.then(|| match var("COLORTERM").as_deref() {
            Some("truecolor" | "24bit") => Depth::True,
            // Windows Terminal has 24-bit color but sets neither COLORTERM nor TERM.
            _ if var("WT_SESSION").is_some() => Depth::True,
            _ if term.contains("256color") => Depth::Xterm256,
            _ => Depth::Ansi16,
        });
        let width = var("COLUMNS").and_then(|c| c.trim().parse().ok()).unwrap_or(80);
        Term { depth, width }
    }

    fn code(&self, c: Rgb, bg: bool) -> String {
        let Rgb(r, g, b) = c;
        match self.depth {
            None => String::new(),
            Some(Depth::True) => format!("\x1b[{};2;{r};{g};{b}m", if bg { 48 } else { 38 }),
            Some(Depth::Xterm256) => format!("\x1b[{};5;{}m", if bg { 48 } else { 38 }, xterm256(c)),
            Some(Depth::Ansi16) => {
                let n = ansi16(c);
                let base = if n < 8 { 30 + n } else { 82 + n };
                format!("\x1b[{}m", base + if bg { 10 } else { 0 })
            }
        }
    }

    fn wrap(&self, c: Rgb, bold: bool, s: &str) -> String {
        if self.depth.is_none() {
            return s.to_string();
        }
        format!("{}{}{s}\x1b[0m", if bold { "\x1b[1m" } else { "" }, self.code(c, false))
    }

    pub fn paint(&self, c: Rgb, s: impl Display) -> String {
        self.wrap(c, false, &s.to_string())
    }

    pub fn bold(&self, c: Rgb, s: impl Display) -> String {
        self.wrap(c, true, &s.to_string())
    }

    /// The pig, `piggybank v<version>` and the tagline, ending in a blank line. Empty unless color is on,
    /// the terminal is at least 60 columns, and it has more than 16 colors.
    pub fn banner(&self) -> String {
        if !matches!(self.depth, Some(Depth::True | Depth::Xterm256)) || self.width < 60 {
            return String::new();
        }
        let color = |ch: u8| PIG_PALETTE.iter().find(|(k, _)| *k == ch).map(|(_, c)| *c);
        let rows: Vec<&[u8]> = PIG.iter().map(|r| r.as_bytes()).collect();
        let mut out = String::new();
        for (i, pair) in rows.chunks(2).enumerate() {
            for x in 0..pair[0].len() {
                let top = color(pair[0][x]);
                let bottom = pair.get(1).and_then(|r| color(r[x]));
                match (top, bottom) {
                    (None, None) => out.push(' '),
                    (Some(t), None) => out += &format!("{}▀\x1b[0m", self.code(t, false)),
                    (None, Some(b)) => out += &format!("{}▄\x1b[0m", self.code(b, false)),
                    (Some(t), Some(b)) => out += &format!("{}{}▀\x1b[0m", self.code(t, false), self.code(b, true)),
                }
            }
            match i {
                4 => out += &format!("  {}", self.bold(ACCENT, format!("piggybank v{}", env!("CARGO_PKG_VERSION")))),
                5 => out += &format!("  {}", self.paint(CREAM, TAGLINE)),
                _ => {}
            }
            out = out.trim_end_matches(' ').to_string();
            out.push('\n');
        }
        out.push('\n');
        out
    }

    /// A rounded-border table. The first column is left-aligned, the rest right-aligned; `footer`, if any,
    /// sits under a rule of its own.
    pub fn table(&self, head: &[&str], rows: &[Vec<String>], footer: Option<Vec<String>>) -> String {
        let mut widths: Vec<usize> = head.iter().map(|h| h.chars().count()).collect();
        for r in rows.iter().chain(footer.iter()) {
            for (w, cell) in widths.iter_mut().zip(r) {
                *w = (*w).max(visible_width(cell));
            }
        }
        let rule = |l: &str, m: &str, r: &str| {
            let segs: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
            format!("{}\n", self.paint(DIM, format!("{l}{}{r}", segs.join(m))))
        };
        let line = |cells: &[String]| {
            let bar = self.paint(DIM, "│");
            let mut s = bar.clone();
            for (i, (cell, w)) in cells.iter().zip(&widths).enumerate() {
                let pad = " ".repeat(w - visible_width(cell));
                s += &if i == 0 { format!(" {cell}{pad} {bar}") } else { format!(" {pad}{cell} {bar}") };
            }
            s + "\n"
        };
        let head: Vec<String> = head.iter().map(|h| self.bold(GOLD, h)).collect();
        let mut out = rule("╭", "┬", "╮") + &line(&head) + &rule("├", "┼", "┤");
        for r in rows {
            out += &line(r);
        }
        if let Some(f) = footer {
            out += &rule("├", "┼", "┤");
            out += &line(&f);
        }
        out + &rule("╰", "┴", "╯")
    }

    /// A static bar of `part / whole`, followed by the percentage. An empty whole is 0.0%.
    pub fn gauge(&self, part: f64, whole: f64) -> String {
        const CELLS: usize = 20;
        let frac = if whole > 0.0 { (part / whole).clamp(0.0, 1.0) } else { 0.0 };
        let filled = (frac * CELLS as f64).round() as usize;
        format!(
            "{}{} {}",
            self.paint(ACCENT, "█".repeat(filled)),
            self.paint(DIM, "░".repeat(CELLS - filled)),
            self.paint(CREAM, format!("{:.1}%", frac * 100.0)),
        )
    }

    /// `✓ what → path`, the path dimmed.
    pub fn done(&self, what: &str, path: impl Display) -> String {
        format!("{} {} {}", self.bold(ACCENT, "✓"), self.paint(CREAM, what), self.arrow(path))
    }

    /// `! msg` in the warning color.
    pub fn warn(&self, msg: impl Display) -> String {
        format!("{} {}", self.bold(WARN, "!"), self.paint(WARN, msg))
    }

    /// `→ path`, dimmed.
    pub fn arrow(&self, path: impl Display) -> String {
        self.paint(DIM, format!("→ {path}"))
    }

    /// Aligned label/value lines, no border: labels dim, values cream.
    pub fn pairs(&self, rows: &[(&str, String)]) -> String {
        let w = rows.iter().map(|(l, _)| l.chars().count()).max().unwrap_or(0);
        rows.iter().map(|(l, v)| format!("{}  {v}\n", self.paint(DIM, format!("{l:<w$}")))).collect()
    }
}

pub fn out() -> &'static Term {
    static T: OnceLock<Term> = OnceLock::new();
    T.get_or_init(|| Term::detect(std::io::stdout().is_terminal()))
}

pub fn err() -> &'static Term {
    static T: OnceLock<Term> = OnceLock::new();
    T.get_or_init(|| Term::detect(std::io::stderr().is_terminal()))
}

/// Print `✗ piggybank: msg` to stderr.
pub fn error(msg: impl Display) {
    eprintln!("{}", err().paint(ERROR, format!("✗ piggybank: {msg}")));
}

pub const TAGLINE: &str = "Keep the change.";

/// Width on screen, ignoring SGR escapes.
fn visible_width(s: &str) -> usize {
    let mut n = 0;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c == 'm' {
                    break;
                }
            }
        } else {
            n += 1;
        }
    }
    n
}

/// 1234567 -> "1,234,567".
pub fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Decimal units, one decimal place: 9800000 -> "9.8 MB".
pub fn bytes(n: u64) -> String {
    if n < 1000 {
        return format!("{n} B");
    }
    let mut v = n as f64 / 1000.0;
    for unit in ["KB", "MB"] {
        if v < 999.95 {
            return format!("{v:.1} {unit}");
        }
        v /= 1000.0;
    }
    format!("{v:.1} GB")
}

pub fn dollars(x: f64) -> String {
    format!("${x:.4}")
}

fn dist(a: Rgb, b: Rgb) -> u32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2) as u32;
    d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)
}

/// Nearest xterm-256 color: the 6x6x6 cube or the gray ramp.
fn xterm256(c: Rgb) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let near = |v: u8| (0..6).min_by_key(|&i| (i32::from(LEVELS[i]) - i32::from(v)).abs()).unwrap();
    let (r, g, b) = (near(c.0), near(c.1), near(c.2));
    let cube = Rgb(LEVELS[r], LEVELS[g], LEVELS[b]);
    let avg = (u32::from(c.0) + u32::from(c.1) + u32::from(c.2)) / 3;
    let gi = ((avg + 5).saturating_sub(8) / 10).min(23) as u8;
    let gv = 8 + 10 * gi;
    if dist(c, Rgb(gv, gv, gv)) < dist(c, cube) {
        232 + gi
    } else {
        16 + 36 * r as u8 + 6 * g as u8 + b as u8
    }
}

/// ANSI-16 slot, 0-15. The brand roles take the slots the VHS theme (docs/demo/theme.tape) gives their colors,
/// since nearest-RGB would turn the pink into gray and lose it against the dim text. Anything else: nearest
/// of the xterm defaults.
fn ansi16(c: Rgb) -> u8 {
    match c {
        ACCENT => return 5,
        GOLD => return 3,
        CREAM => return 7,
        DIM => return 8,
        _ => {}
    }
    const P: [Rgb; 16] = [
        Rgb(0, 0, 0), Rgb(205, 0, 0), Rgb(0, 205, 0), Rgb(205, 205, 0),
        Rgb(0, 0, 238), Rgb(205, 0, 205), Rgb(0, 205, 205), Rgb(229, 229, 229),
        Rgb(127, 127, 127), Rgb(255, 0, 0), Rgb(0, 255, 0), Rgb(255, 255, 0),
        Rgb(92, 92, 255), Rgb(255, 0, 255), Rgb(0, 255, 255), Rgb(255, 255, 255),
    ];
    (0..16).min_by_key(|&i| dist(c, P[i as usize])).unwrap()
}

/// The pig from the logo: the `<g class="s pig">` group of docs/public/piggybank-animated.svg, cropped to
/// x 1-30, y 8-30 and padded to an even row count. One char per pixel; `.` is transparent.
const PIG: [&str; 24] = [
    ".....................K........",
    "....................KLK.......",
    "............KKKKK..KLPK.......",
    "........KKKKDDDDLKKMPPMK......",
    ".......KLLLLLLLLLMMMMMMK......",
    ".....KKLLLLLLLLMMMMMMMKK......",
    ".KK.KLLLLLLLMMMMMMMMMMMMK.....",
    "KMKKLLLLLLMMMMMMMMMMMWKMMKK...",
    "KMKKLLLLMMMMMMMMMMMMMKKMMQQK..",
    ".KKLLLMMMMMMMMMMMMMMMMMMRQLQK.",
    ".KKLMMMMMMMMMMMMMMMMMMMMRDQDQK",
    "..KMMMMMMMMMMMMMMMMMPPPMRDQDQK",
    "..KMMMMMMMMMMMMMMMMMMMMMRQQQQK",
    "..KMMMMMMMMMMMMMMMMMMMMMRQQQK.",
    "...KMMMMMMMMMMMMMMMMMMMMRQQK..",
    "...KMMMMMMMMMMMMMMMMMMRRRKK...",
    "....KMMMMMMMMMMMMMMMRRRRK.....",
    ".....KKMMMMMMMMMMMRRRRKKK.....",
    ".....KMMMRKDDDKKKMMMRKDDDK....",
    ".....KMMMRKDDDK.KMMMRKDDDK....",
    ".....KMMMRKDDDK.KMMMRKDDDK....",
    ".....KMMMRKKKK..KMMMRKKKK.....",
    "......KKKK.......KKKK.........",
    "..............................",
];

const PIG_PALETTE: [(u8, Rgb); 8] = [
    (b'K', Rgb(0x3b, 0x1d, 0x2e)),
    (b'L', Rgb(0xfd, 0xd5, 0xdf)),
    (b'P', Rgb(0xee, 0x5f, 0x86)),
    (b'D', Rgb(0xb8, 0x4a, 0x6c)),
    (b'M', Rgb(0xf6, 0xa3, 0xb8)),
    (b'W', Rgb(0xff, 0xff, 0xff)),
    (b'Q', Rgb(0xf2, 0x8a, 0xa6)),
    (b'R', Rgb(0xe2, 0x76, 0x93)),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn depth(is_tty: bool, env: &[(&str, &str)]) -> Option<Depth> {
        let var = |k: &str| env.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()).filter(|v| !v.is_empty());
        Term::detect_with(is_tty, var).depth
    }

    #[test]
    fn a_dumb_terminal_gets_no_color_unless_forced() {
        assert_eq!(depth(true, &[("TERM", "dumb")]), None);
        assert_eq!(depth(true, &[("TERM", "dumb"), ("COLORTERM", "truecolor")]), None);
        assert_eq!(depth(true, &[("TERM", "dumb"), ("CLICOLOR_FORCE", "1")]), Some(Depth::Ansi16));
    }

    #[test]
    fn a_terminal_gets_color_and_a_pipe_does_not() {
        let tty = |env: &[(&str, &str)]| depth(true, env);
        assert_eq!(tty(&[("TERM", "xterm")]), Some(Depth::Ansi16));
        assert_eq!(tty(&[("TERM", "xterm-256color")]), Some(Depth::Xterm256));
        assert_eq!(tty(&[("TERM", "xterm"), ("COLORTERM", "24bit")]), Some(Depth::True));
        assert_eq!(tty(&[("TERM", "xterm"), ("NO_COLOR", "1")]), None);
        assert_eq!(depth(false, &[("TERM", "xterm-256color")]), None);
    }
}
