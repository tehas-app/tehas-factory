# forge.sock: the relay's rules, ported

Status: built (tehas-app/tehas-factory#5666, F8b).

The blueprint relay of a cycle (`console/cycle/src/relay.rs`) holds a
cycle's issue writes to a set of rules. forge.sock serves the same writes,
and more, to a cycle's container through the supervisor
(`console/forge-supervise`). Its `rules` module holds each relay rule, in
the relay's own order, on the writes of a cycle's session
(`Ours(Cycle)`, and its one merge, `merge-as`, asked as `Ours(CycleMerge)`). A planning turn's and an
App session's writes have their texts masked (`rules::told`) and no other
rule; a person's session has none.

## Where each rule applies

| Rule | blueprint-writes | code-host-writes | ticket-writes |
| --- | --- | --- | --- |
| Text masked, mentions broken | title, body | a change's title and body, an edit's, a comment's; a merge's subject, its mentions as they came | a label's words, their mentions as they came; a name the mask changes is refused |
| Marker refused | yes | no: pi-rukas v1.0.0 writes its spec block (`extension/src/issue-spec-block.ts:30`, `:205`) into a change's body | none written |
| Used approval mark refused | yes, until 3.0 | no | none written |
| Own and created issues | comment, edit | no such op | no such op on the list |
| The count of 50 | one count for every write of every write port | the same count | the same count |
| Read-only run | nothing written, nothing counted | the same | the same |
| Time from arrival, 60 s least | yes | yes | yes |
| Dedupe of a second open | yes | no such op | no such op |
| Edit at the supervisor's revision | yes | no such op | no such op |

A cycle's ticket-writes rows on the list (mark, unmark, ensure-mark) are
refused by the host's scope rule for a cycle before the rules are asked
(`scopes.rs`: a cycle files, notes and edits tickets alone), so no ticket
write of a cycle reaches them today; were one admitted, the count, the
read-only run and the time would hold it.

The answers: a text refused is `refused` of `invalid`; past the count, or
off the cycle's issues, `forbidden`; a read-only run `refused` of
`read-only`; too little time left `unavailable`, not sent; a second open
held `refused` of `exists`; a call whose scope word the upstream does not know
`forbidden` with `not-served` (a call under `cycle-lend` goes once more as `session` first, but for a cycle's merge: #5821), which is no rule of the relay's; a write answered so is given back to the count of 50, since nothing of it was sent on. The host's own answers pass back as they came.

## The relay's checks, in its order

Lines of `console/cycle/src/relay.rs` at the head F8b starts from; none
moved from the lines the brief names.

| Relay check (lines) | Held in `rules` by | Test (forge-supervise unless named) |
| --- | --- | --- |
| Project shape (186-190) | The frame names no project; the host's handle is its own project's | `rules::tests::a_frame_names_no_project_and_a_member_naming_one_is_refused` |
| Op list (191-193) | The list's three blueprint-writes rows; any other word is no row | `rules::tests::only_three_blueprint_writes_are_ruled` |
| Number of 1 to 20 digits, none for open (194-210) | The port's number type; an open's type has no number | `rules::tests::the_number_is_the_ports_number` |
| Same project (211-215) | As the project shape | `rules::tests::a_frame_names_no_project_and_a_member_naming_one_is_refused` |
| Mask and mention break, first (216-220, 246-257) | `posted` | `rules::tests::a_title_and_a_body_are_posted_masked_and_notify_nobody` |
| Marker refusal (221-223) | `checked` | `rules::tests::a_marker_anywhere_is_refused`, `rules::tests::the_plan_refuses_iff_the_posted_text_holds_a_marker` |
| Used approval mark refusal (226-232) | `checked` | `rules::tests::a_text_that_reads_as_a_used_approval_mark_is_refused` |
| Field shape per op (233-241) | The types; an edit with no text is refused | `rules::tests::a_write_missing_its_text_is_refused` |
| Count of 50 (289, 91) | `permitted`, one count for every write port | `rules::tests::a_cycle_makes_at_most_fifty_writes_on_every_port_together`; Kani K7 |
| Comment on own or created (297) | `permitted` | `rules::tests::a_comment_goes_on_the_cycles_issue_or_one_it_created`; Kani K8 |
| Edit on created only (302) | `permitted` | `rules::tests::an_edit_goes_only_on_an_issue_the_cycle_created`; Kani K8 |
| Serial relay (350-398) | One lock from the permit through the make | `edge::tests::ruled::two_connections_at_once_make_at_most_fifty_writes`, `edge::tests::ruled::two_connections_at_once_open_a_title_once` |
| Run once (473) | A frame is read once and answered once; no write is asked again by the supervisor | `edge::tests::ruled::a_write_whose_end_is_not_known_is_asked_once` |
| ANSWER_BY 110 s, a future time clamped (102, 484-489) | `ends_by`, from the frame's arrival | `rules::tests::a_write_ends_inside_the_wait_of_its_client`, `edge::tests::ruled::a_writes_calls_end_by_its_arrival_and_its_wait_counts`; Kani K9 |
| Read-only: nothing written, nothing counted (586-589) | `State::admit` | `rules::tests::a_read_only_run_writes_nothing_and_counts_nothing`, `edge::tests::ruled::a_read_only_cycle_writes_nothing_through_the_edge` |
| LEAST 60 s (590-595) | `in_time` | `rules::tests::a_write_ends_inside_the_wait_of_its_client`; Kani K9 |
| Counted after the permit and the time (596) | `State::admit` | `rules::tests::a_write_the_scope_does_not_permit_is_not_counted` |
| Dedupe of a second open (615-633, 645-668) | `make`, `settle` | the seven open tests below; Kani K10 |
| The search of an open (749-787) | `opened` | `rules::tests::an_open_whose_match_the_site_does_not_vouch_for_as_ours_is_not_made_again` and the open tests below |
| Conditional edit, no marker set or dropped (673-704) | `make` | `rules::tests::an_edit_of_an_issue_another_account_changed_after_the_read_is_not_made` |
| A new blueprint has no marker, text body (635-639); a comment none (672) | `make`, `Writer` | `edge::tests::ruled::a_cycles_comment_answers_the_link_of_what_it_wrote` |
| A created issue joins the scope (620, 642, 648) | `make` | `rules::tests::an_issue_opened_joins_the_cycles_scope_by_the_number_the_site_answers` |

## The relay's tests, one by one

| Relay test (line) | Its test here |
| --- | --- |
| `open_with_title_and_body_is_an_open` (897) | `rules::tests::an_open_with_a_title_and_a_body_is_an_open` |
| `the_three_ops_and_their_fields_are_planned` (911) | `rules::tests::the_three_ops_and_their_fields_are_planned` |
| `a_write_missing_its_text_is_refused` (962) | `rules::tests::a_write_missing_its_text_is_refused` |
| `a_field_value_that_looks_like_an_option_stays_a_value` (987) | `rules::tests::a_field_value_that_looks_like_an_option_stays_a_value` |
| `a_title_and_a_body_are_kept_whole` (1008) | `rules::tests::a_title_and_a_body_are_kept_whole` |
| `a_title_and_a_body_are_posted_masked_and_notify_nobody` (1029) | `rules::tests::a_title_and_a_body_are_posted_masked_and_notify_nobody` |
| `without_a_project_every_request_is_refused` (1068) | `rules::tests::a_frame_names_no_project_and_a_member_naming_one_is_refused` |
| `a_comment_goes_on_the_cycles_issue_or_one_it_created` (1081) | `rules::tests::a_comment_goes_on_the_cycles_issue_or_one_it_created` |
| `an_edit_goes_only_on_an_issue_the_cycle_created` (1099) | `rules::tests::an_edit_goes_only_on_an_issue_the_cycle_created` |
| `a_cycle_runs_at_most_fifty_writes` (1125) | `rules::tests::a_cycle_makes_at_most_fifty_writes_on_every_port_together` |
| `only_three_ops_are_relayed` (1140) | `rules::tests::only_three_blueprint_writes_are_ruled` |
| `another_project_is_refused` (1160) | `rules::tests::a_frame_names_no_project_and_a_member_naming_one_is_refused` |
| `the_number_is_one_number_in_digits` (1172) | `rules::tests::the_number_is_the_ports_number` |
| `a_text_that_reads_as_a_used_approval_mark_is_refused` (1190) | `rules::tests::a_text_that_reads_as_a_used_approval_mark_is_refused` |
| `a_marker_with_a_character_the_posted_text_drops_is_refused` (1230) | `rules::tests::a_marker_with_a_character_the_posted_text_drops_is_refused` |
| `a_marker_anywhere_is_refused` (1252) | `rules::tests::a_marker_anywhere_is_refused` |
| `serve_answers_a_request_with_the_link_of_what_it_wrote` (1369) | `edge::tests::ruled::a_cycles_comment_answers_the_link_of_what_it_wrote` |
| `a_request_holding_a_name_off_the_closed_list_is_refused_and_names_it` (1395) | `wire::tests::a_frame_is_admitted_iff_it_holds_exactly_the_three_members`, `edge::tests::a_frame_naming_a_handle_or_a_token_is_refused_and_nothing_is_sent` |
| `serve_takes_the_body_from_its_own_file` (1427) | `edge::tests::ruled::a_cycles_comment_answers_the_link_of_what_it_wrote` (the body is the call's own member) |
| `serve_refuses_without_writing` (1455) | `edge::tests::a_refused_call_asks_the_host_nothing` |
| `a_symlink_or_an_oversized_body_is_refused` (1473) | `wire::tests::a_length_is_judged_before_the_body_and_a_trailing_byte_is_refused`, `edge::tests::a_length_past_the_bound_closes_the_connection` (no file is read: the frame is the request) |
| `serve_lets_a_cycle_edit_the_issue_it_created_and_no_other` (1545) | `edge::tests::ruled::a_cycle_edits_the_issue_it_created_and_no_other` |
| `an_edit_of_an_issue_another_account_changed_after_the_read_is_not_made` (1709) | `rules::tests::an_edit_of_an_issue_another_account_changed_after_the_read_is_not_made` |
| `an_edit_whose_read_fails_is_not_made` (1747) | `rules::tests::an_edit_whose_read_fails_is_not_made` |
| `an_open_that_may_have_been_made_and_was_joins_the_scope` (1800) | `rules::tests::an_open_that_may_have_been_made_and_was_joins_the_scope` |
| `an_older_issue_of_ours_with_the_same_text_does_not_join_the_scope` (1826) | `rules::tests::an_older_issue_of_ours_with_the_same_text_does_not_join_the_scope` |
| `an_open_whose_search_gives_other_hits_says_it_may_have_been_opened` (1843) | `rules::tests::an_open_whose_search_gives_other_hits_says_it_may_have_been_opened` |
| `an_open_the_site_refuses_says_it_could_not_open` (1874) | `rules::tests::an_open_the_site_refuses_says_it_could_not_open` |
| `an_open_whose_title_search_answers_empty_is_not_settled` (1894) | `rules::tests::an_open_whose_title_search_answers_empty_is_not_settled` |
| `an_open_whose_match_the_site_does_not_vouch_for_as_ours_is_not_made_again` (1918) | `rules::tests::an_open_whose_match_the_site_does_not_vouch_for_as_ours_is_not_made_again` |
| `an_open_no_read_can_settle_says_to_look_before_trying_again` (1949) | `rules::tests::an_open_no_read_can_settle_says_to_look_before_trying_again` |
| `a_second_open_of_a_title_whose_end_is_not_known_is_refused` (2013) | `rules::tests::a_second_open_of_a_title_whose_end_is_not_known_is_refused` |
| `a_second_open_finds_the_first_made_and_answers_its_link` (2025) | `rules::tests::a_second_open_finds_the_first_made_and_answers_its_link` |
| `an_open_not_found_is_never_opened_again_in_its_cycle` (in place of two tests that opened a title again after a minute) | `rules::tests::an_open_not_found_is_never_opened_again_in_its_cycle` |
| `an_open_of_another_title_goes_through_while_one_is_unknown` (2100) | `rules::tests::an_open_of_another_title_goes_through_while_one_is_unknown` |
| `an_edit_refused_of_a_body_with_a_marker_says_why` (2117) | `rules::tests::an_edit_refused_of_a_body_with_a_marker_is_answered_with_the_refusal` |
| `a_write_the_site_refuses_is_answered_in_our_words` (2148) | `rules::tests::a_write_the_site_refuses_is_answered_with_its_outcome` |
| `an_issue_opened_joins_the_cycles_scope_by_the_number_the_site_answers` (2167) | `rules::tests::an_issue_opened_joins_the_cycles_scope_by_the_number_the_site_answers` |
| `a_request_left_at_the_end_is_answered_1` (2182) | `edge::tests::ruled::a_frame_after_the_stop_is_not_run` |
| `answer_request_refuses_what_the_scope_does_not_permit_and_runs_nothing` (2201) | `rules::tests::a_write_the_scope_does_not_permit_is_not_counted` |
| `the_relay_asks_no_token_and_writes_through_the_port` (2225) | `edge::tests::ruled::a_cycles_write_rides_the_port_as_the_cycle_and_is_counted` |
| `a_request_ends_inside_the_wait_of_its_client` (2252) | `rules::tests::a_write_ends_inside_the_wait_of_its_client`, `edge::tests::ruled::a_writes_calls_end_by_its_arrival_and_its_wait_counts` |
| `a_comment_whose_end_is_not_known_says_so` (2295) | `rules::tests::a_comment_whose_end_is_not_known_says_so` |
| `a_read_only_instance_relays_nothing` (2321) | `rules::tests::a_read_only_run_writes_nothing_and_counts_nothing`, `edge::tests::ruled::a_read_only_cycle_writes_nothing_through_the_edge` |
| `no_relay_case_moves_the_read_only_name_of_the_process` (2345) | `rules::tests::no_rules_case_moves_the_read_only_name_of_the_process` |
| `an_answer_no_one_read_is_removed_once_stale` (2358) | None needed: no answer is left on disk; it is written on the connection that asked |
| `tehas_ask_opens_through_the_readers_of_the_relay` (2419) | None here: the container's client of forge.sock is pi-rukas's, not `host/sandbox/tehas-ask`; the wiring unit (F9) tests it end to end |
| `tehas_ask_comments_on_its_cycle_issue` (2433) | As above |
| `tehas_ask_edits_the_issue_it_created` (2445) | As above |

## Beside the relay's

- `console/cycle/tests/forge_rules.rs`: the rules plan as `relay::plan`
  plans over 20 000 seeded field sets, and permit as the relay's scope
  permits (`Scope::permits_seam`, a test-only seam) over 200 seeded
  sequences of 80 writes. A field the forge's typed call cannot carry is
  refused by the relay, so nothing here is looser.
- `edge::tests::ruled::two_connections_at_once_make_at_most_fifty_writes`
  and `two_connections_at_once_open_a_title_once`: two connections of one
  cycle at once.
- `rules::tests::a_cycles_change_text_is_posted_masked_and_keeps_a_spec_block`,
  `edge::tests::ruled::a_cycles_change_text_goes_up_posted` and
  `edge::tests::ruled::a_turns_writes_are_not_held_by_a_cycles_rules`.
- `edge::tests::masked`: every write of the list, asked as a cycle and as a
  planning turn with a made-up secret in each of its texts, carries none of
  it. `console/tests/posted_roads.rs` lists the other places a text goes to
  the code host from.
- Kani, `rules::proofs`: K7 (`k7_open`, `k7_edit`, `k7_comment`,
  `k7_other`), K8 (`k8_open`, `k8_edit`, `k8_comment`, `k8_other`), K9
  (`k9_until`, `k9_left`), K10 (`k10_ours`, `k10_none`, `k10_cannot`).
  The mask and the marker check stay the core's, held by property tests,
  not by Kani.
