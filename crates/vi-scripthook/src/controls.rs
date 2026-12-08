//! What the scripts are told of the keyboard and the mouse, a frame for each tick (`vi_js::keys`).
//!
//! What happens between two ticks comes from the messages of the game's window (`vi_process::listen`): a key or a
//! button going down and coming up, the wheel, how far the mouse moved, what was typed. What is held is kept from
//! those, and set right by asking Windows a few times a second: asking for every key takes a tenth of a millisecond,
//! too long for every frame. While the window is not listened at, Windows is asked every tick, and the frames tell
//! what is held and what changed between two askings.

use std::time::{Duration, Instant};

use tracing::{info, warn};
use vi_js::keys::{Frame, KeySet};
use vi_process::{
  input,
  listen::{self, Event, ListenError},
};

/// How long between two tries to listen at the game's window, which the game makes some time after it starts.
const TRY_EVERY: Duration = Duration::from_secs(1);
/// How long what is held is kept from the window's messages alone, before Windows is asked again.
const ASK_EVERY: Duration = Duration::from_millis(250);
/// Shift, Ctrl and Alt as the window's messages name them, whichever side was pressed; and the six keys they are.
const EITHER_SIDE: std::ops::RangeInclusive<u16> = 0x10..=0x12;
const SIDES: std::ops::RangeInclusive<u16> = 0xA0..=0xA5;

#[derive(Default)]
pub struct Controls {
  held: KeySet,
  /// When Windows was last asked what is held. `None` while another program is in front.
  asked: Option<Instant>,
  listening: Listening,
}

#[derive(Default)]
enum Listening {
  #[default]
  NotTried,
  /// The game had no window yet, when last tried.
  NoWindow(Instant),
  Started,
  /// Windows refused: said once, and not tried again.
  Refused,
}

impl Controls {
  /// The frame for the tick at `now`.
  pub fn frame(&mut self, now: Instant) -> Frame {
    self.listen(now);
    let events = listen::take();
    // Another program is in front: what is typed and clicked there is none of the scripts' business.
    if !input::has_foreground_window() {
      self.held = KeySet::new();
      self.asked = None;
      return Frame::default();
    }
    let mut frame = Frame {
      pointer: input::pointer(),
      ..Frame::default()
    };
    let before = self.held;
    let mut sides_changed = false;
    for event in events {
      sides_changed |= matches!(event, Event::Key { code, .. } if EITHER_SIDE.contains(&code));
      self.note(&mut frame, &before, event);
    }
    match self.asked {
      // Back in front: what is held now was pressed for another program, if at all.
      None => {
        self.held = held_now();
        self.asked = Some(now);
      }
      Some(then) if !self.is_listening() || now.saturating_duration_since(then) >= ASK_EVERY => {
        self.set_right(&mut frame, 1..input::KEY_CODES);
        self.asked = Some(now);
      }
      // The messages do not say which Shift it was: Windows does.
      Some(_) if sides_changed => self.set_right(&mut frame, SIDES),
      Some(_) => {}
    }
    frame.held = self.held;
    frame
  }

  fn is_listening(&self) -> bool {
    matches!(self.listening, Listening::Started)
  }

  /// Takes one event into the frame, and into what is held; `before` is what was held in the frame before.
  fn note(&mut self, frame: &mut Frame, before: &KeySet, event: Event) {
    match event {
      Event::Key { code, down: true } => {
        // A key that is held sends "down" again and again: only one that was up was pressed.
        if !before.contains(code) {
          frame.pressed.insert(code);
        }
        self.held.insert(code);
      }
      Event::Key { code, down: false } => {
        // A key that came up was held, or went down in this very frame.
        if before.contains(code) || frame.pressed.contains(code) {
          frame.released.insert(code);
        }
        self.held.remove(code);
      }
      Event::Wheel(notches) => frame.wheel += notches,
      Event::Moved { x, y } => frame.moved = (frame.moved.0.saturating_add(x), frame.moved.1.saturating_add(y)),
      Event::Typed(character) => frame.typed.push(character),
    }
  }

  /// Asks Windows about `keys`, and tells as pressed or released what it holds differently from what was kept.
  fn set_right(&mut self, frame: &mut Frame, keys: impl Iterator<Item = u16>) {
    for key in keys {
      match (self.held.contains(key), input::is_key_down(key)) {
        (false, true) => {
          frame.pressed.insert(key);
          self.held.insert(key);
        }
        (true, false) => {
          frame.released.insert(key);
          self.held.remove(key);
        }
        _ => {}
      }
    }
  }

  fn listen(&mut self, now: Instant) {
    let due = match self.listening {
      Listening::NotTried => true,
      Listening::NoWindow(then) => now.saturating_duration_since(then) >= TRY_EVERY,
      Listening::Started | Listening::Refused => false,
    };
    if !due {
      return;
    }
    self.listening = match listen::start() {
      Ok(()) => {
        info!("listening at the game's window: the wheel, the mouse's motion and what is typed reach the scripts");
        Listening::Started
      }
      Err(ListenError::NoWindow) => Listening::NoWindow(now),
      Err(error) => {
        warn!(%error, "the scripts are told what is held, and not of the wheel, the mouse's motion or what is typed");
        Listening::Refused
      }
    };
  }
}

fn held_now() -> KeySet {
  let mut held = KeySet::new();
  input::keys_down().into_iter().for_each(|key| held.insert(key));
  held
}
