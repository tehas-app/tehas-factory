//! The probe host's side of what the world's minor 3.1.0 added: the code
//! host's `diff` and `merge-ways`, its writes' `set-draft` and `merge-as`,
//! and the `runs` resource. Only the probe of `Kind::Forward` reaches it:
//! its exports forward each call here. The probe of `Kind::Older` imports
//! none of it, as a component built for 3.0.0 does not. The shim does not
//! ask a component for any of it yet, so the probe host answers each
//! `refused` of `unsupported`, as the ports' own default does, and opens
//! no runs handle.

use tehas_adapter_api::bindings::tehas::adapter::http::Outbound;
use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::cross::to;
use tehas_ports::{Outcome, Refusal};
use wasmtime::component::{LinkerInstance, Resource, ResourceType};

use super::{Ctx, HeldCodeHost, HeldCodeHostWrites, Host};

/// The host's runs handle, as the probe would hold one: it opens none.
pub(crate) struct HeldRuns;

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

/// The runs resource 3.1.0 added.
fn runs(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    i.resource("runs", ResourceType::host::<HeldRuns>(), |_: Ctx<'_>, _| {
        Ok(())
    })?;
    i.func_wrap("[static]runs.open", |_: Ctx<'_>, _: (w::Actor, String)| {
        Ok(unsupported::<Resource<HeldRuns>>())
    })?;
    i.func_wrap(
        "[method]runs.take-reports",
        |_: Ctx<'_>, _: (Resource<HeldRuns>,)| Ok((Vec::<w::Report>::new(),)),
    )?;
    i.func_wrap(
        "[method]runs.list-runs",
        |_: Ctx<'_>, _: (Resource<HeldRuns>, w::RunFilter, u32)| Ok(unsupported::<w::TookRun>()),
    )?;
    i.func_wrap(
        "[method]runs.run",
        |_: Ctx<'_>, _: (Resource<HeldRuns>, String)| Ok(unsupported::<w::Run>()),
    )?;
    Ok(())
}
