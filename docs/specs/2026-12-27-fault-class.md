# Spec: whose fault a cycle's end was (r24-fault-class)

Status: spec, not built. For 2.4, roadmap item `r24-fault-class`.

The roadmap item: a cycle's end says whose fault it was, whether a retry
may help, and its trace. These are fields beside the outcome, under
`r22-cycle-stops`. The outcome words stay closed; a real error word waits
for 3.0 (`r30-api`). The owner ruled the words, the order and this page's
role on 2026-12-27 (tehas-infra `docs/plans/2026-12-27-fault-classes.md`,
sections 3 and 8).

This page is the home of the table that gives a fault its word.
tehas-infra links here and keeps only the platform's part: who ended a run
(its `docs/specs/2026-12-23-platform-port.md`, section 12).

## 1. The five words

| Word | Whose fault | Retry may help | In Yokoten's `versions@4` |
| --- | --- | --- | --- |
| `model` | the model's work failed | no | `failed` |
| `provider` | the model's supplier was out | yes | `outage` |
| `limit` | a limit the cycle was given ended it | no | `aborted` |
| `platform` | the platform ended the run, lost it, or failed a step for it | yes | `aborted` |
| `unknown` | none of the above can be shown | no | `aborted` |

The set is closed, as the outcome words are: a sixth word is a major
change. A runner's abort with no failure kind and no sign from the
platform is `unknown`; tehas's own programs get no word of their own.

## 2. Which ends get a word

- `failed`: always one word.
- `handoff` and `parked`: only `provider`, when the provider was out.
  Otherwise none.
- `offered`, `merged`, `stopped` and `refused`: none.
- A planning turn: none.

This keeps the counts equal to Yokoten's shares: Yokoten puts a failed,
handed-off or parked run with an outage in `outage`, and the other handoffs
and parks in their own shares, not in `failed` or `aborted`.

## 3. The table

The first row that fits wins. `provider` comes first, above the platform's
signs, so `provider` counts what Yokoten's `outage` counts.

| # | When | Word |
| --- | --- | --- |
| 1 | the provider was out: `provider_outage` is 1, or the failure kind is `provider` | `provider` |
| 2 | the run's end from the industry says `platform` (section 5) | `platform` |
| 3 | the run's end says `bound`, or the factory names a cap it enforced itself: a time, memory or turns it set | `limit` |
| 4 | the run's end says `command`, or there is no run's end from the industry, and the factory names a failure kind other than `provider` or `cap` | `model` |
| 5 | anything else | `unknown` |

The inputs are facts the factory already keeps (`provider_outage`,
`failure_kind`, `cap`) and one new one, `ended_by`, from the industry.
A cycle that ran in the factory's own container has no `ended_by`: row 2
and the `bound` of row 3 never fit, and the word comes from the factory's facts
alone.

Which caps are `limit` (ruled, question 2): a cap the runner named, as its
turns, and tehas's own stops for a bound it set: `wall-clock`, `stall`,
`disk` and `process-limit`. `container-killed` (a kill tehas did not send)
and `signal` (a stop signal came to `tehas work`) are caps in the record,
but the factory did not cause them and cannot say who did, so they do not
fit row 3 and end `unknown`. This is the port's rule for a 137 alone.

The retry flag follows from the word alone (section 1). It is advice to a
reader, a person or a program. It starts nothing, and the factory's own
retry after an outage (`how` = `outage-retry`) does not change. Every
`model` fault says no, `tooling` and `setup` included (ruled, question 3).

## 4. Where the fields sit

One pure function, beside `tehas_core::outcome::end`, decides the word
from the same line and the new `ended_by`. It is the one owner of the
table (R1). The outcome and its words do not change.

| Where | Fields | Left out when |
| --- | --- | --- |
| the store's history row of a work cycle | `fault_class`, `retry` | no word |
| the event `cycle.ended` (`tehas_ports::events::CycleEnded`) | `faultClass`, `retry` | no word |

The trace id is the cycle's `CycleId`, `<blueprint>-<attempt>` (ruled,
question 1). It is already beside the new fields: `cycle` in `cycle.ended`,
`issue` and `attempt` in the history row and in `runs`. No new field
carries it.
| `runs` in `state/analytics.db` | `fault_class` (one of the five or NULL), `retry` (1, 0 or NULL) | NULL with no word, and on every run from before the columns |

Each is an added, optional field: the 2.x contract grows, nothing in it
changes meaning. Analytics adds the two columns within schema 8, as its
rule allows. `End` and `Stop` keep their words. A new enum `FaultClass` in
`tehas_ports::events::words` holds the five, exhaustive like `End`.

## 5. The platform's part, from the industry

The industry alone asks the platform port for a run, so it alone knows who
ended it. It passes one field, `ended_by`, with the run's end it hands to
the factory:

| `ended_by` | When |
| --- | --- |
| `command` | the port's run end says `command` |
| `bound` | the port's run end says `bound` |
| `platform` | the port's run end says `platform`; also a step for the run that failed on the port, or a run that was `Gone` without a wipe |
| `unknown` | the port's run end says `unknown`, or nothing above can be shown |

The four words and how each adapter tells them are tehas-infra's, in the
port's spec, section 12. The industry folds its own two signs (a failed
step, a lost run) into `platform`, so the factory reads one field.

Today a cycle runs in the factory's own container and no run's end comes
from the industry. The hand-off arrives with cycle isolation
(`r25-cycle-isolation`, 2.9). Until then every cycle has no `ended_by`,
and the word `platform` is not given.

The industry reads the word back from `cycle.ended` and puts it, as
`tehas.fault.class`, on `tehas.cycle.duration` and `tehas.run.duration`.
No counter: a histogram's count is the number of ends (tehas-infra
`docs/specs/2026-12-26-metrics.md`).

## 6. What Yokoten reads

Yokoten reads the analytics copy the industry posts. With this, it can
read `runs.fault_class` and `runs.retry` and need not work out whose fault
a run was from `provider_outage`, `failure_kind` and `cap` on its own.
`versions@4` needs no change.

- `provider` is Yokoten's `outage`, exactly, on every run.
- Without `ended_by`, `model` is `failed` and `limit` with `unknown` is
  `aborted`, exactly.
- With `ended_by`, a run the platform ended may carry a failure kind too.
  It is `platform` here and `failed` in `versions@4`. The two differ by
  those runs.
- A copy from before the columns has them NULL. A reader falls back to its
  own rule there.

Yokoten keeps its own rule for now (ruled, question 5). When `ended_by`
exists, with `r25-cycle-isolation`, Yokoten decides whether to count by
`fault_class`. The gap above, a platform end with a failure kind, is the
reason to decide then.

## 7. Questions, ruled

The owner ruled all five on 2026-12-27, by delegation ("your
recommendations are my decisions"). The options are kept for the record.

1. **The trace id.** The roadmap item asks for "its trace" and does not
   fix its form. Options: the cycle id the events already carry
   (`CycleId`), or an OpenTelemetry trace id (32 hex characters) that the
   industry's logs and metrics could share. **Ruled:** `CycleId` now,
   beside the fault class (section 4). An OpenTelemetry trace id waits
   until tracing exists, later.
2. **Caps nobody chose.** The factory names `container-killed` (a kill
   tehas did not send) and `signal` (a stop signal came to `tehas work`)
   as caps, so the first draft of row 3 gave `limit`. The port's rule
   calls a 137 alone `unknown`. Options: `limit` or `unknown`. **Ruled:**
   `limit` only when the factory itself enforced a cap it set (a time,
   memory or turns). A kill or signal it did not cause, or cannot
   attribute, is `unknown`. Both are `aborted` in Yokoten either way.
3. **`model` and a retry.** The handed-over plan leaves a retry of a
   `model` fault to the factory. Options: no for every kind, or yes for
   some, such as `tooling` or `setup`. **Ruled:** no for every `model`
   fault. A retry flag that loops on a broken setup costs more than it
   saves.
4. **The carrier of `ended_by`.** Which command or message brings the
   run's end from the industry. **Ruled:** left to `r25-cycle-isolation`.
   This page fixes only the field and its four words.
5. **`versions@4` with a platform word.** Once `ended_by` arrives, should
   Yokoten count by `fault_class` for its shares, or keep its own rule?
   **Ruled:** Yokoten keeps its own rule for now and decides with
   `r25-cycle-isolation` (section 6).
