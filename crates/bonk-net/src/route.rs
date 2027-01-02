// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::cell::RefCell;
use std::fmt;
use std::sync::{PoisonError, RwLock};

use ureq::Proxy;

use crate::tor::Proof;
use crate::{ProxyAddress, ProxyError};

enum Route {
    Direct,
    Proxy(Proxy, String),
    Tor(Proxy, Proof, String),
    Blocked(String),
}

pub(crate) enum Exit<'a> {
    OutsideTor(Option<&'a Proxy>),
    Tor(&'a Proxy, &'a Proof),
}

static ROUTE: RwLock<Route> = RwLock::new(Route::Direct);

thread_local! {
    static TRIED: RefCell<Option<Proxy>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked(String);

impl fmt::Display for Blocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "network closed: {}", self.0)
    }
}

impl std::error::Error for Blocked {}

fn proxy_at(address: &ProxyAddress) -> Result<Proxy, ProxyError> {
    Proxy::new(address.secret_url().expose()).map_err(|_| ProxyError::Refused)
}

pub fn route_through(address: &ProxyAddress) -> Result<(), ProxyError> {
    set(Route::Proxy(proxy_at(address)?, address.to_string()));
    Ok(())
}

pub fn route_through_tor(address: &ProxyAddress) -> Result<(), ProxyError> {
    let proof = Proof::of(address)?;
    set(Route::Tor(proxy_at(address)?, proof, address.to_string()));
    Ok(())
}

pub fn through<T>(address: &ProxyAddress, run: impl FnOnce() -> T) -> Result<T, ProxyError> {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            TRIED.with_borrow_mut(|tried| *tried = None);
        }
    }
    let proxy = proxy_at(address)?;
    TRIED.with_borrow_mut(|tried| *tried = Some(proxy));
    let _restore = Restore;
    Ok(run())
}

pub fn route_direct() {
    set(Route::Direct);
}

pub fn block(reason: &str) {
    set(Route::Blocked(reason.to_owned()));
}

fn set(route: Route) {
    *ROUTE.write().unwrap_or_else(PoisonError::into_inner) = route;
}

#[must_use]
pub fn shown() -> String {
    match &*ROUTE.read().unwrap_or_else(PoisonError::into_inner) {
        Route::Direct => "direct".to_owned(),
        Route::Proxy(_, address) | Route::Tor(_, _, address) => format!("proxy {address}"),
        Route::Blocked(_) => "network closed".to_owned(),
    }
}

pub(crate) fn leave<T>(open: impl FnOnce(Exit<'_>) -> T) -> Result<T, Blocked> {
    if let Some(proxy) = TRIED.with_borrow(Clone::clone) {
        return Ok(open(Exit::OutsideTor(Some(&proxy))));
    }
    let route = ROUTE.read().unwrap_or_else(PoisonError::into_inner);
    Ok(open(match &*route {
        Route::Direct => Exit::OutsideTor(None),
        Route::Proxy(proxy, _) => Exit::OutsideTor(Some(proxy)),
        Route::Tor(proxy, proof, _) => Exit::Tor(proxy, proof),
        Route::Blocked(reason) => return Err(Blocked(reason.clone())),
    }))
}
