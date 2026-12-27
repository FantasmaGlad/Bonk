// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::any::Any;

#[cfg(target_os = "linux")]
mod linux;

pub struct Awake {
    hold: Option<Box<dyn Any + Send>>,
}

impl Awake {
    #[must_use]
    pub fn none() -> Self {
        Self { hold: None }
    }

    #[must_use]
    pub fn held(hold: Box<dyn Any + Send>) -> Self {
        Self { hold: Some(hold) }
    }

    #[must_use]
    pub fn is_held(&self) -> bool {
        self.hold.is_some()
    }
}

#[cfg(target_os = "linux")]
#[must_use]
pub fn keep_awake(why: &str) -> Awake {
    match linux::inhibit(why) {
        Ok(lock) => Awake::held(Box::new(lock)),
        Err(error) => {
            log::warn!(target: "bonk::hal", error:% = error; "the system may sleep during the operation");
            Awake::none()
        }
    }
}

#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn keep_awake(_why: &str) -> Awake {
    Awake::none()
}
