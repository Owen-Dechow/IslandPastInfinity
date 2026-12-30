//! Scripts are async functions that run a little every frame, like Unity's coroutines.
//!
//! ```ignore
//! async fn greet(s: Script) {
//!     let _hold = s.hold_player();
//!     s.say("Hello!").await;
//!     if s.ask_yes_no("Sail away?").await {
//!         s.fade(true, true).await;
//!     }
//! }
//! runner.spawn(greet(script.clone()));
//! ```

use crate::{input::Input, ui::Ui};
use std::{
    cell::{Ref, RefCell, RefMut},
    future::{Future, poll_fn},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

/// Runs scripts side by side. Dropping it cancels them all.
#[derive(Default)]
pub struct Runner(Vec<Pin<Box<dyn Future<Output = ()>>>>);

impl Runner {
    pub fn spawn(&mut self, script: impl Future<Output = ()> + 'static) {
        self.0.push(Box::pin(script));
    }

    /// Runs every script up to its next wait. Call once per frame.
    pub fn update(&mut self) {
        let mut context = Context::from_waker(Waker::noop());
        self.0.retain_mut(|script| script.as_mut().poll(&mut context).is_pending());
    }
}

/// What scripts share with the main loop.
#[derive(Default)]
struct Stage {
    ui: Ui,
    input: Input,
    dt: f32,
    holds: u32,
}

/// A script's handle to the game. Clones all point at the same stage.
#[derive(Clone, Default)]
pub struct Script(Rc<RefCell<Stage>>);

impl Script {
    pub fn begin_frame(&self, input: Input, dt: f32) {
        let mut stage = self.0.borrow_mut();
        stage.input = input;
        stage.dt = dt;
    }

    pub fn input(&self) -> Input {
        self.0.borrow().input
    }

    pub fn dt(&self) -> f32 {
        self.0.borrow().dt
    }

    pub fn ui(&self) -> Ref<'_, Ui> {
        Ref::map(self.0.borrow(), |s| &s.ui)
    }

    pub fn ui_mut(&self) -> RefMut<'_, Ui> {
        RefMut::map(self.0.borrow_mut(), |s| &mut s.ui)
    }

    /// Keeps the player from walking until the returned value is dropped.
    #[must_use]
    pub fn hold_player(&self) -> Hold {
        self.0.borrow_mut().holds += 1;
        return Hold(self.clone());
    }

    pub fn player_held(&self) -> bool {
        self.0.borrow().holds > 0
    }

    /// Waits for the next frame.
    pub async fn frame(&self) {
        let mut waited = false;
        poll_fn(|_| if std::mem::replace(&mut waited, true) { Poll::Ready(()) } else { Poll::Pending }).await
    }

    pub async fn wait(&self, seconds: f32) {
        let mut left = seconds;
        while left > 0.0 {
            self.frame().await;
            left -= self.dt();
        }
    }

    /// Returns at once if the condition already holds.
    pub async fn wait_until(&self, condition: impl Fn(&Input) -> bool) {
        while !condition(&self.input()) {
            self.frame().await;
        }
    }
}

pub struct Hold(Script);

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.0.borrow_mut().holds -= 1;
    }
}
