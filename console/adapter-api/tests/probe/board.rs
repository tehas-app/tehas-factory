//! The probe host's `board` resource: each method of the world's, asked
//! of the site's board handle. Where the host lies with `Lie::Board`, its
//! `open` answers that outcome in place of the site's board: with
//! `refused(unsupported)` it is the probe that leaves the board to the
//! host, whose `Join` answers over the other handles.

use std::num::NonZeroU64;

use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::cross::{from, to};
use tehas_ports::{At, Board, Got, TargetId};
use wasmtime::component::{LinkerInstance, Resource, ResourceType};

use super::tickets::bound;
use super::{arg, got, twice_whole, Ctx, HeldBoard, Host, Lie};

type Handles = Box<dyn Board + Send>;
type H = Resource<HeldBoard>;

fn board<'a>(s: &'a mut Ctx<'_>, h: &H) -> wasmtime::Result<&'a mut Handles> {
    s.data_mut().handle::<Handles>(h.rep())
}

/// Links the `board` resource of the world into `i`.
pub fn link(i: &mut LinkerInstance<'_, Host>) -> wasmtime::Result<()> {
    i.resource(
        "board",
        ResourceType::host::<HeldBoard>(),
        |mut s: Ctx<'_>, rep| s.data_mut().drop_handle::<Handles>(rep),
    )?;
    i.func_wrap(
        "[static]board.open",
        |mut s: Ctx<'_>, (by, caller): (w::Actor, String)| {
            let lie = s.data().lie().clone();
            let opened = s.data_mut().open::<HeldBoard, Handles>(
                by,
                caller,
                |site, by, caller| match lie {
                    Lie::Board(o) => Err(o),
                    _ => site.board(by, caller),
                },
            )?;
            Ok((opened,))
        },
    )?;
    i.func_wrap(
        "[method]board.take-reports",
        |mut s: Ctx<'_>, (h,): (H,)| {
            let reports = board(&mut s, &h)?.take_reports();
            Ok((reports.iter().map(to::report).collect::<Vec<_>>(),))
        },
    )?;
    i.func_wrap(
        "[method]board.open-work",
        |mut s: Ctx<'_>, (h, ask, n): (H, w::BoardAsk, u32)| {
            let ask = arg(from::board_ask(ask))?;
            let lie = s.data().lie().clone();
            let answer = board(&mut s, &h)?.open_work(&ask, bound(n)?);
            let answer = answer.map(|mut o| {
                o.items = twice_whole(&lie, Ok(o.items)).unwrap_or_default();
                o
            });
            Ok(got(answer, |o| to::open_work(&o)))
        },
    )?;
    i.func_wrap(
        "[method]board.work-item",
        |mut s: Ctx<'_>, (h, key, ask): (H, w::TicketKey, w::BoardAsk)| {
            let key = arg(from::ticket_key(key))?;
            let ask = arg(from::board_ask(ask))?;
            let answer = board(&mut s, &h)?.work_item(&key, &ask);
            Ok(got(answer, |i| to::work_item(&i)))
        },
    )?;
    i.func_wrap(
        "[method]board.closed-work",
        |mut s: Ctx<'_>, (h, ask, since, n): (H, w::BoardAsk, i64, u32)| {
            let ask = arg(from::board_ask(ask))?;
            let lie = s.data().lie().clone();
            let answer = board(&mut s, &h)?.closed_work(&ask, At::new(since), bound(n)?);
            Ok(got(twice_whole(&lie, answer), |l| to::work_items(&l)))
        },
    )?;
    i.func_wrap(
        "[method]board.target-work",
        |mut s: Ctx<'_>, (h, ask, target, n): (H, w::BoardAsk, String, u32)| {
            let ask = arg(from::board_ask(ask))?;
            let lie = s.data().lie().clone();
            let answer = board(&mut s, &h)?.target_work(&ask, &TargetId::new(target), bound(n)?);
            Ok(got(twice_whole(&lie, answer), |l| to::work_items(&l)))
        },
    )?;
    i.func_wrap(
        "[method]board.open-changes",
        |mut s: Ctx<'_>, (h, ask, n): (H, w::ChangeAsk, u32)| {
            let ask = arg(from::change_ask(ask))?;
            let lie = s.data().lie().clone();
            let answer = board(&mut s, &h)?.open_changes(&ask, bound(n)?);
            Ok(got(twice_whole(&lie, answer), |l| {
                to::whole(&l, to::change_item)
            }))
        },
    )?;
    i.func_wrap(
        "[method]board.as-blockers",
        |mut s: Ctx<'_>, (h, numbers): (H, Vec<String>)| {
            let numbers: Vec<NonZeroU64> = arg(from::list(numbers, |n| from::nonzero(&n)))?;
            let answer = board(&mut s, &h)?.as_blockers(&numbers);
            let answer: Vec<(String, Result<w::Blocker, w::Outcome>)> = answer
                .into_iter()
                .map(|(n, b): (NonZeroU64, Got<_>)| {
                    (
                        n.get().to_string(),
                        b.map(|b| to::blocker(&b)).map_err(|o| to::outcome(&o)),
                    )
                })
                .collect();
            Ok((answer,))
        },
    )?;
    Ok(())
}
