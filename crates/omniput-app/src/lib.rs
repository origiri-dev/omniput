//! Lets an app use the buttons of a tablet while it is in front.
//!
//! `omniput-tablet` holds the tablet for itself: apps never see its buttons,
//! only the keys and menus they are set to in omniput. An app that has uses for
//! them of its own says so through an [`AppLink`]. While one of its windows is
//! in front,
//!
//! - the controls it names come to it as [`Event`]s and do nothing else,
//! - all others keep doing what omniput is set to,
//! - the pen is a pen, with pressure, also where omniput makes it a mouse.
//!
//! When the app goes to the back, ends or crashes, all is as before.
//!
//! An app works the same without omniput: the link then stays silent, and the
//! app gets the buttons from the system. On Windows omniput leaves tablets to
//! the driver of their maker, so there is nothing to link to and the link is
//! always silent.
//!
//! This crate depends on nothing and has a license of its own (MIT or
//! Apache-2.0), so that any app may use it.

pub mod protocol;

#[cfg(target_os = "linux")]
mod linux;

pub use protocol::{Control, Event, Wanted};

/// The connection of an app to omniput. It comes about whenever omniput runs,
/// and again when omniput is started anew.
pub struct AppLink {
    #[cfg(target_os = "linux")]
    inner: linux::Link,
}

impl AppLink {
    /// Starts looking for omniput. `wake` is called, from another thread, when
    /// there are [`Self::events`] to take.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        #[cfg(target_os = "linux")]
        return Self {
            inner: linux::Link::new(protocol::socket_path(), Box::new(wake)),
        };
        #[cfg(not(target_os = "linux"))]
        {
            let _ = wake;
            Self {}
        }
    }

    /// Says that a window of the app is in front and what it uses there, or, with
    /// `None`, that none is. To be called as often as is convenient: only changes
    /// are sent.
    pub fn set_front(&self, wanted: Option<Wanted>) {
        #[cfg(target_os = "linux")]
        self.inner.set_front(wanted);
        #[cfg(not(target_os = "linux"))]
        let _ = wanted;
    }

    /// Takes what happened since the last call. Whatever is pressed is also
    /// released, even if omniput ends meanwhile.
    pub fn events(&self) -> Vec<Event> {
        #[cfg(target_os = "linux")]
        return self.inner.events();
        #[cfg(not(target_os = "linux"))]
        Vec::new()
    }
}
