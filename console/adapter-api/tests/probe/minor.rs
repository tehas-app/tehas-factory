//! The probe host's side of what the world's minor 3.1.0 added: the code
//! host's `diff` and `merge-ways`, its writes' `set-draft` and `merge-as`,
//! and the `runs` resource. Only the probe of `Kind::Forward` reaches it:
//! its exports forward each call here. The probe of `Kind::Older` imports
//! none of it, as a component built for 3.0.0 does not. The code host's
//! four are asked of the site's handles, as every method of 3.0.0 is. The
//! shim does not ask a component for the runs yet, so the probe host
//! answers each `refused` of `unsupported`, as the ports' own default
//! does, and opens no runs handle.

use tehas_adapter_api::bindings::tehas::adapter::http::Outbound;
use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::cross::{from, to};
use tehas_ports::{ChangeNo, CodeHost, CodeHostWrites, CommitId, Outcome, Refusal};
use wasmtime::component::{LinkerInstance, Resource, ResourceType};

use super::{arg, got, Ctx, HeldCodeHost, HeldCodeHostWrites, Host};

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

/// The request the probe host answers for a change's diff: what the shim
/// must send back, unchanged, to have the bytes.
pub fn diff(no: &str, limit: &str) -> Outbound {
    Outbound {
        origin: "api".into(),
        method: "GET".into(),
        path: "/diff/{no}".into(),
        args: vec![("no".into(), no.into())],
        query: vec![("limit".into(), limit.into())],
        headers: vec![("accept".into(), "text/x-diff".into())],
        body: None,
    }
}

fn no(text: &str) -> wasmtime::Result<ChangeNo> {
    arg(from::nonzero(text).map(ChangeNo::from))
}

fn reads<'a>(
    s: &'a mut Ctx<'_>,
    h: &Resource<HeldCodeHost>,
) -> wasmtime::Result<&'a mut Box<dyn CodeHost + Send>> {
    super::peek(s.data_mut())?;
    s.data_mut().handle::<Box<dyn CodeHost + Send>>(h.rep())
}

fn writes<'a>(
    s: &'a mut Ctx<'_>,
    h: &Resource<HeldCodeHostWrites>,
) -> wasmtime::Result<&'a mut Box<dyn CodeHostWrites + Send>> {
    super::peek(s.data_mut())?;
    s.data_mut()
        .handle::<Box<dyn CodeHostWrites + Send>>(h.rep())
}

/// The code host's reads 3.1.0 added, asked of the site's code host
/// handle. `diff` is a sink, as `download` is: the host's method reads
/// the diff from the fake, keeps its bytes against the request it
/// answers, and the probe host's `http` gives them back when the shim
/// sends that request.
fn code_host(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    i.func_wrap(
        "[method]code-host.diff",
        |mut s: Ctx<'_>, (h, change, limit): (Resource<HeldCodeHost>, String, String)| {
            let most = arg(from::decimal(&limit))?;
            let change_no = no(&change)?;
            let mut bytes = Vec::new();
            let answer = reads(&mut s, &h)?.diff(change_no, most, &mut bytes);
            let answer = answer.map(|()| {
                let req = diff(&change, &limit);
                s.data_mut().sunk.push((req.clone(), bytes));
                req
            });
            Ok(got(answer, |req| req))
        },
    )?;
    i.func_wrap(
        "[method]code-host.merge-ways",
        |mut s: Ctx<'_>, (h,): (Resource<HeldCodeHost>,)| {
            let answer = reads(&mut s, &h)?.merge_ways();
            Ok(got(answer, to::merge_ways))
        },
    )?;
    Ok(())
}

/// The code host's writes 3.1.0 added, asked of the site's code host
/// write handle.
fn code_host_writes(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    i.func_wrap(
        "[method]code-host-writes.set-draft",
        |mut s: Ctx<'_>, (h, change, draft): (Resource<HeldCodeHostWrites>, String, bool)| {
            let change_no = no(&change)?;
            let answer = writes(&mut s, &h)?.set_draft(change_no, draft);
            Ok(got(answer, |()| ()))
        },
    )?;
    i.func_wrap(
        "[method]code-host-writes.merge-as",
        |mut s: Ctx<'_>,
         (h, change, head, how, subject, drop_head): (
            Resource<HeldCodeHostWrites>,
            String,
            String,
            w::MergeHow,
            Option<String>,
            bool,
        )| {
            let change_no = no(&change)?;
            let head = arg(CommitId::new(head).map_err(|_| from::MALFORMED))?;
            let answer = writes(&mut s, &h)?.merge_as(
                change_no,
                &head,
                from::merge_how(how),
                subject.as_deref(),
                drop_head,
            );
            Ok(got(answer, |()| ()))
        },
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
