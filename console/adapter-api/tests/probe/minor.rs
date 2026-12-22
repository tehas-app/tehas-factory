//! The probe host's side of what the world's minor 3.1.0 added: the code
//! host's `diff` and `merge-ways`, its writes' `set-draft` and `merge-as`,
//! and the `runs` resource. Only the probe of `Kind::Forward` reaches it:
//! its exports forward each call here. The probe of `Kind::Older` imports
//! none of it, as a component built for 3.0.0 does not. The runs handle
//! is the site's: the probe host opens it and asks it each method, as it
//! does the handles of 3.0.0. The shim does not ask a component for the
//! rest yet, so the probe host answers each `refused` of `unsupported`,
//! as the ports' own default does.

use tehas_adapter_api::bindings::tehas::adapter::http::Outbound;
use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::cross::{from, to};
use tehas_ports::{Outcome, Refusal, Runs};
use wasmtime::component::{LinkerInstance, Resource, ResourceType};

use super::{arg, got, Ctx, HeldCodeHost, HeldCodeHostWrites, Host, Lie};

/// The host's runs handle, as the probe holds it.
pub(crate) struct HeldRuns;

type Handles = Box<dyn Runs + Send>;

fn unsupported<T>() -> (Result<T, w::Outcome>,) {
    (Err(to::outcome(&Outcome::Refused(Refusal::Unsupported))),)
}

/// Links what 3.1.0 added into `i`.
pub fn link(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    code_host(i)?;
    code_host_writes(i)?;
    runs(i)
}

/// The code host's reads 3.1.0 added.
fn code_host(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    i.func_wrap(
        "[method]code-host.diff",
        |_: Ctx<'_>, _: (Resource<HeldCodeHost>, String, String)| Ok(unsupported::<Outbound>()),
    )?;
    i.func_wrap(
        "[method]code-host.merge-ways",
        |_: Ctx<'_>, _: (Resource<HeldCodeHost>,)| Ok(unsupported::<w::MergeWays>()),
    )?;
    Ok(())
}

/// The code host's writes 3.1.0 added.
fn code_host_writes(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    i.func_wrap(
        "[method]code-host-writes.set-draft",
        |_: Ctx<'_>, _: (Resource<HeldCodeHostWrites>, String, bool)| Ok(unsupported::<()>()),
    )?;
    i.func_wrap(
        "[method]code-host-writes.merge-as",
        |_: Ctx<'_>,
         _: (
            Resource<HeldCodeHostWrites>,
            String,
            String,
            w::MergeHow,
            Option<String>,
            bool,
        )| Ok(unsupported::<()>()),
    )?;
    Ok(())
}

/// The runs resource 3.1.0 added, each method asked of the site's runs
/// handle. Where the host lies with `Lie::Runs`, a list answers those
/// runs whatever was asked.
fn runs(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    i.resource(
        "runs",
        ResourceType::host::<HeldRuns>(),
        |mut s: Ctx<'_>, rep| s.data_mut().drop_handle::<Handles>(rep),
    )?;
    i.func_wrap(
        "[static]runs.open",
        |mut s: Ctx<'_>, (by, caller): (w::Actor, String)| {
            let opened =
                s.data_mut()
                    .open::<HeldRuns, Handles>(by, caller, |site, by, caller| {
                        site.runs(by, caller)
                    })?;
            Ok((opened,))
        },
    )?;
    i.func_wrap(
        "[method]runs.take-reports",
        |mut s: Ctx<'_>, (h,): (Resource<HeldRuns>,)| {
            let held = s.data_mut().handle::<Handles>(h.rep())?;
            let reports = held.take_reports().unwrap_or_default();
            Ok((reports.iter().map(to::report).collect::<Vec<_>>(),))
        },
    )?;
    i.func_wrap(
        "[method]runs.list-runs",
        |mut s: Ctx<'_>, (h, filter, first): (Resource<HeldRuns>, w::RunFilter, u32)| {
            let filter = arg(from::run_filter(filter))?;
            let first = std::num::NonZeroU32::new(first)
                .ok_or_else(|| wasmtime::format_err!("the probe was asked a page of none"))?;
            let host = s.data_mut();
            if let Lie::Runs(lie) = host.lie().clone() {
                return Ok((Ok(w::TookRun {
                    items: lie,
                    more: false,
                }),));
            }
            let answer = host.handle::<Handles>(h.rep())?.runs(&filter, first);
            Ok(got(answer, |t| to::took_run(&t)))
        },
    )?;
    i.func_wrap(
        "[method]runs.run",
        |mut s: Ctx<'_>, (h, id): (Resource<HeldRuns>, String)| {
            let id = arg(from::run_id(&id))?;
            let answer = s.data_mut().handle::<Handles>(h.rep())?.run(id);
            Ok(got(answer, |r| to::run(&r)))
        },
    )?;
    Ok(())
}
