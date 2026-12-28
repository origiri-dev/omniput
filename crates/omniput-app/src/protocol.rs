//! What is said over the socket: lines of text.
//!
//! The app says [`Front`], as a whole each time: `front all`, `front pen:1 pad:0`,
//! or `back`. omniput says [`Event`]s: `down pen:1 a1b2`, `up pen:1`, `turn ring:0 0.05`.
//! Lines that are not understood are skipped, so either side can be newer.

use std::fmt;
use std::str::FromStr;

/// Something on a pen or a tablet that is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Control {
    /// A button of the pen: 1, 2 or 3, from the tip up as Linux counts them.
    PenButton(u8),
    /// A button of the tablet, from 0, in the order Wayland counts them.
    PadButton(u32),
    /// A ring of the tablet, from 0.
    Ring(u32),
}

impl fmt::Display for Control {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PenButton(n) => write!(f, "pen:{n}"),
            Self::PadButton(n) => write!(f, "pad:{n}"),
            Self::Ring(n) => write!(f, "ring:{n}"),
        }
    }
}

/// A line that is not understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unknown;

impl FromStr for Control {
    type Err = Unknown;

    fn from_str(text: &str) -> Result<Self, Unknown> {
        let (kind, number) = text.split_once(':').ok_or(Unknown)?;
        let n: u32 = number.parse().map_err(|_| Unknown)?;
        match kind {
            "pen" => u8::try_from(n).map(Self::PenButton).map_err(|_| Unknown),
            "pad" => Ok(Self::PadButton(n)),
            "ring" => Ok(Self::Ring(n)),
            _ => Err(Unknown),
        }
    }
}

/// What an app in front uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// Everything, as while it lets the user press what a shortcut shall be.
    All,
    /// These only; the order does not matter.
    Only(Vec<Control>),
}

impl Wanted {
    pub fn has(&self, control: Control) -> bool {
        match self {
            Self::All => true,
            Self::Only(controls) => controls.contains(&control),
        }
    }
}

/// Whether the app is in front, and what it uses there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Front(pub Option<Wanted>);

impl fmt::Display for Front {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            None => f.write_str("back"),
            Some(Wanted::All) => f.write_str("front all"),
            Some(Wanted::Only(controls)) => {
                f.write_str("front")?;
                controls
                    .iter()
                    .try_for_each(|control| write!(f, " {control}"))
            }
        }
    }
}

impl FromStr for Front {
    type Err = Unknown;

    fn from_str(line: &str) -> Result<Self, Unknown> {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("back") => Ok(Self(None)),
            Some("front") => {
                let words: Vec<_> = words.collect();
                Ok(Self(Some(if words == ["all"] {
                    Wanted::All
                } else {
                    // What only a newer app knows cannot be given to it.
                    Wanted::Only(words.iter().filter_map(|word| word.parse().ok()).collect())
                })))
            }
            _ => Err(Unknown),
        }
    }
}

/// What was done with a control the app uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// `pen` is the number in the pen that pressed its button, if it has one: the
    /// same as the hardware serial that Wayland tells.
    Down {
        control: Control,
        pen: Option<u64>,
    },
    Up {
        control: Control,
    },
    /// A ring was turned by `angle` radians, clockwise above 0.
    Turn {
        ring: u32,
        angle: f32,
    },
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Down { control, pen: None } => write!(f, "down {control}"),
            Self::Down {
                control,
                pen: Some(pen),
            } => write!(f, "down {control} {pen:x}"),
            Self::Up { control } => write!(f, "up {control}"),
            Self::Turn { ring, angle } => write!(f, "turn {} {angle}", Control::Ring(*ring)),
        }
    }
}

impl FromStr for Event {
    type Err = Unknown;

    fn from_str(line: &str) -> Result<Self, Unknown> {
        let mut words = line.split_whitespace();
        let kind = words.next().ok_or(Unknown)?;
        let control: Control = words.next().ok_or(Unknown)?.parse()?;
        let value = words.next();
        match (kind, control) {
            ("down", _) => {
                let pen = value.map(|pen| u64::from_str_radix(pen, 16)).transpose();
                Ok(Self::Down {
                    control,
                    pen: pen.map_err(|_| Unknown)?,
                })
            }
            ("up", _) => Ok(Self::Up { control }),
            ("turn", Control::Ring(ring)) => {
                let angle: f32 = value.ok_or(Unknown)?.parse().map_err(|_| Unknown)?;
                angle
                    .is_finite()
                    .then_some(Self::Turn { ring, angle })
                    .ok_or(Unknown)
            }
            _ => Err(Unknown),
        }
    }
}

/// Where `omniput-tablet` listens: only for this user, on this PC. `None` where
/// the system gives the user no place of their own.
#[cfg(target_os = "linux")]
pub fn socket_path() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty())?;
    Some(std::path::PathBuf::from(dir).join("omniput-tablet-apps.sock"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_again() {
        let controls = vec![
            Control::PenButton(2),
            Control::PadButton(11),
            Control::Ring(0),
        ];
        let fronts = [
            None,
            Some(Wanted::All),
            Some(Wanted::Only(vec![])),
            Some(Wanted::Only(controls)),
        ];
        for front in fronts.map(Front) {
            assert_eq!(front.to_string().parse(), Ok(front));
        }
        let control = Control::PenButton(3);
        for event in [
            Event::Down {
                control,
                pen: Some(0x00c0_ffee_1234),
            },
            Event::Down {
                control: Control::PadButton(0),
                pen: None,
            },
            Event::Up { control },
            Event::Turn {
                ring: 1,
                angle: -0.087_266_46,
            },
        ] {
            assert_eq!(event.to_string().parse(), Ok(event));
        }
    }

    #[test]
    fn what_is_not_known_is_left_out() {
        let front: Front = "front pen:1 dial:4 pad:x pad:2".parse().unwrap();
        assert_eq!(
            front.0,
            Some(Wanted::Only(vec![
                Control::PenButton(1),
                Control::PadButton(2)
            ]))
        );
        for line in [
            "",
            "hello",
            "down",
            "down pen",
            "down pen:1 xyz",
            "turn pen:1 2",
            "turn ring:0 NaN",
            "turn ring:0",
        ] {
            assert!(line.parse::<Event>().is_err(), "{line:?}");
        }
        assert!("frontal".parse::<Front>().is_err());
    }
}
