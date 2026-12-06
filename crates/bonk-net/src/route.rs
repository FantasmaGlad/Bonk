use std::cell::RefCell;
use std::fmt;
use std::sync::{PoisonError, RwLock};

use ureq::Proxy;

use crate::{ProxyAddress, ProxyError};

enum Route {
    Direct,
    /// The proxy and its address as shown, password masked.
    Proxy(Proxy, String),
    Blocked(String),
}

static ROUTE: RwLock<Route> = RwLock::new(Route::Direct);

thread_local! {
    static TRIED: RefCell<Option<Proxy>> = const { RefCell::new(None) };
}

/// The network is closed for the process: an unknown route must never fall back to a direct connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked(String);

impl fmt::Display for Blocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "network closed: {}", self.0)
    }
}

impl std::error::Error for Blocked {}

/// Every later request of the process goes through `address`; an unreachable proxy is an error, never a
/// direct connection.
///
/// # Errors
/// Address refused by the HTTP client.
pub fn route_through(address: &ProxyAddress) -> Result<(), ProxyError> {
    let proxy = Proxy::new(address.secret_url().expose()).map_err(|_| ProxyError::Refused)?;
    set(Route::Proxy(proxy, address.to_string()));
    Ok(())
}

/// `run` reaches the network through `address` on this thread only; the route of the process, and every other
/// thread, stay as they are.
///
/// # Errors
/// Address refused by the HTTP client.
pub fn through<T>(address: &ProxyAddress, run: impl FnOnce() -> T) -> Result<T, ProxyError> {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            TRIED.with_borrow_mut(|tried| *tried = None);
        }
    }
    let proxy = Proxy::new(address.secret_url().expose()).map_err(|_| ProxyError::Refused)?;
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

/// The route of the process as a person reads it, the password masked.
#[must_use]
pub fn shown() -> String {
    match &*ROUTE.read().unwrap_or_else(PoisonError::into_inner) {
        Route::Direct => "direct".to_owned(),
        Route::Proxy(_, address) => format!("proxy {address}"),
        Route::Blocked(_) => "network closed".to_owned(),
    }
}

pub(crate) fn proxy() -> Result<Option<Proxy>, Blocked> {
    if let Some(proxy) = TRIED.with_borrow(Clone::clone) {
        return Ok(Some(proxy));
    }
    match &*ROUTE.read().unwrap_or_else(PoisonError::into_inner) {
        Route::Direct => Ok(None),
        Route::Proxy(proxy, _) => Ok(Some(proxy.clone())),
        Route::Blocked(reason) => Err(Blocked(reason.clone())),
    }
}
