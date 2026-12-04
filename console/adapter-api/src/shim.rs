//! The ports' traits over one pass's instance of an adapter (10.2, 10.6: a
//! pass is one instance). Every answer crosses through `cross::from`, so a
//! caller sees the ports' types and outcomes alone. A call that traps is
//! the port's failure: `Unavailable { why: Server, sent: Maybe }`, never a
//! value, and the handle reports it. What core answers itself (a token, a
//! person's sign-in) is answered here and never asked of the adapter.

use std::sync::{Arc, Mutex, MutexGuard};

use tehas_ports::{
    Account, AccountId, Actor, Caller, Got, Identity, Login, Outcome, Passing, PortName,
    ProjectName, Realm, Refusal, Report, Reports, Scope, Secret, Sent, SignInCode, SignInState,
    Standing, Token, WebLink,
};
use wasmtime::component::{Instance, ResourceAny};
use wasmtime::Store;

use crate::bindings;
use crate::cross::{from, to};

/// What a call that trapped answers. The adapter may have sent its
/// request before it trapped, so a write is never taken as not sent.
pub const TRAPPED: Outcome = Outcome::Unavailable {
    why: Passing::Server,
    sent: Sent::Maybe,
};

/// One pass's instance: its store and the world's exports.
struct Pass<T: 'static> {
    store: Store<T>,
    world: bindings::Adapter,
}

/// One pass's instance of an adapter, which makes the handles of its site.
pub struct Adapter<T: 'static> {
    pass: Arc<Mutex<Pass<T>>>,
    realms: Vec<Realm>,
}

fn lock<T>(pass: &Mutex<Pass<T>>) -> MutexGuard<'_, Pass<T>> {
    pass.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl<T: Send + 'static> Adapter<T> {
    /// The adapter of a pass, from its instance: the world's exports and
    /// the realms it serves, asked once.
    pub fn new(mut store: Store<T>, instance: &Instance) -> wasmtime::Result<Adapter<T>> {
        let world = bindings::Adapter::new(&mut store, instance)?;
        let realms = world
            .tehas_adapter_site()
            .call_realms(&mut store)?
            .into_iter()
            .map(from::realm)
            .collect();
        Ok(Adapter {
            pass: Arc::new(Mutex::new(Pass { store, world })),
            realms,
        })
    }

    /// The realms it serves, as `Site::realms`.
    pub fn realms(&self) -> &[Realm] {
        &self.realms
    }

    /// An identity handle, as `Site::identity`.
    pub fn identity(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Identity + Send>> {
        let mut pass = lock(&self.pass);
        let Pass { store, world } = &mut *pass;
        let opened = world.tehas_adapter_site().identity().call_open(
            &mut *store,
            &to::actor(by),
            &caller.as_str().to_string(),
        );
        match opened {
            Ok(Ok(handle)) => Ok(Box::new(Handle {
                pass: Arc::clone(&self.pass),
                handle,
                trapped: 0,
            })),
            Ok(Err(o)) => Err(from::outcome(o)),
            Err(_) => Err(TRAPPED),
        }
    }
}

/// A handle of the adapter's: its resource in the pass's instance, and the
/// calls of it that trapped since the last take.
struct Handle<T: 'static> {
    pass: Arc<Mutex<Pass<T>>>,
    handle: ResourceAny,
    trapped: u32,
}

impl<T> Drop for Handle<T> {
    fn drop(&mut self) {
        let mut pass = lock(&self.pass);
        // A trapped instance cannot drop it; the pass ends with the
        // instance either way.
        let _ = self.handle.resource_drop(&mut pass.store);
    }
}

impl<T: Send + 'static> Handle<T> {
    /// A call of the identity resource, its answer read by `read`.
    fn identity<W, R>(
        &mut self,
        call: impl FnOnce(
            &bindings::exports::tehas::adapter::site::GuestIdentity,
            &mut Store<T>,
            ResourceAny,
        )
            -> wasmtime::Result<Result<W, bindings::tehas::adapter::outcome::Outcome>>,
        read: impl FnOnce(W) -> Got<R>,
    ) -> Got<R> {
        let answer = {
            let mut pass = lock(&self.pass);
            let Pass { store, world } = &mut *pass;
            call(&world.tehas_adapter_site().identity(), store, self.handle)
        };
        match answer {
            Ok(Ok(value)) => read(value),
            Ok(Err(o)) => Err(from::outcome(o)),
            Err(_) => {
                self.trapped += 1;
                Err(TRAPPED)
            }
        }
    }
}

impl<T: Send + 'static> Reports for Handle<T> {
    fn take_reports(&mut self) -> Vec<Report> {
        let answer = {
            let mut pass = lock(&self.pass);
            let Pass { store, world } = &mut *pass;
            world
                .tehas_adapter_site()
                .identity()
                .call_take_reports(&mut *store, self.handle)
        };
        let mut reports: Vec<Report> = answer
            .map(|r| r.into_iter().map(from::report).collect())
            .unwrap_or_default();
        if self.trapped > 0 {
            let mut own = Report::new(PortName::Identity, TRAPPED);
            own.calls = std::mem::take(&mut self.trapped);
            reports.push(own);
        }
        reports
    }
}

impl<T: Send + 'static> Identity for Handle<T> {
    fn me(&mut self) -> Got<Account> {
        self.identity(|g, s, h| g.call_me(s, h), |a| Ok(from::account(a)))
    }

    fn standing(&mut self, who: &AccountId) -> Got<Standing> {
        let who = who.as_str().to_string();
        self.identity(
            |g, s, h| g.call_standing(s, h, &who),
            |x| Ok(from::standing(x)),
        )
    }

    fn account(&mut self, who: &AccountId) -> Got<Account> {
        let who = who.as_str().to_string();
        self.identity(
            |g, s, h| g.call_account(s, h, &who),
            |a| Ok(from::account(a)),
        )
    }

    fn account_by_login(&mut self, login: &Login) -> Got<Account> {
        let login = login.as_str().to_string();
        self.identity(
            |g, s, h| g.call_account_by_login(s, h, &login),
            |a| Ok(from::account(a)),
        )
    }

    fn is_organisation(&mut self, name: &Login) -> Got<bool> {
        let name = name.as_str().to_string();
        self.identity(|g, s, h| g.call_is_organisation(s, h, &name), Ok)
    }

    fn assignable(&mut self, who: &AccountId) -> Got<bool> {
        let who = who.as_str().to_string();
        self.identity(|g, s, h| g.call_assignable(s, h, &who), Ok)
    }

    /// Core mints the factory's tokens (10.2).
    fn token(&mut self, _scope: Scope) -> Got<Token> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }

    /// Core mints the factory's tokens (10.2).
    fn token_over(&mut self, _scope: Scope, _projects: &[ProjectName]) -> Got<Token> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }

    fn sign_in_link(&self, state: &SignInState) -> Got<WebLink> {
        let state = state.as_str().to_string();
        let answer = {
            let mut pass = lock(&self.pass);
            let Pass { store, world } = &mut *pass;
            world.tehas_adapter_site().identity().call_sign_in_link(
                &mut *store,
                self.handle,
                &state,
            )
        };
        match answer {
            Ok(Ok(text)) => from::web_link(text),
            Ok(Err(o)) => Err(from::outcome(o)),
            // `&self`: the trap is not counted, as the trait gives no
            // handle to count it on.
            Err(_) => Err(TRAPPED),
        }
    }

    /// Core keeps a person's sign-in (10.2, 10.10).
    fn signed_in(&mut self, _code: &SignInCode) -> Got<(Account, Secret)> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
}
