#!/usr/bin/env bash
# The laws of the rig, the whole-address law of the readers and the laws of
# the person rule on the package the pin names, one script for both gate
# workflows: these lines stand once, and the desk can run the very step. The
# staged release is the one argument: the component at its root with the
# route table and the operations in the dist beside it, as the release
# carries them; the entry is the vetted one that stands beside the checkout,
# the same bytes the hold read above. The laws of the readers on the staged
# component run first, alone: the whole-address law, the law of a text's
# files, the law of a ticket's marks and the two laws of what an ask by
# marks comes back with. Each takes its component from
# TEHAS_PINWORLD_DIR the way the rig laws do. They are ignored tests, asked
# for here: with no release there each fails, and one that did not stand
# green by its name falls the step
# (tehas-app/tehas-factory#5236, tehas-app/tehas-factory#5578). The run then fails when its
# filters match no test at all, and the log must hold a green line of the
# rig module for each of the five laws that end at the answer of a
# credential call: the mint, the App, the group, the sign in and the made
# App, beside the two laws of the App on the upstream row: the direct path
# and the typed client's walk of the row end to end, and beside the round
# law of the standing pair, whose token rides both of its requests. The
# laws of host::person_laws run beside them, each asked by name in the
# filters and checked by name in the log. So do the laws of a foreign node,
# over the staged documents and over the staged component, and the law of a
# limit, which a call answers with its time, and the law of a list the site
# refuses, which the component asks again in smaller pages, and the law of the
# open work asked by label, also behind an industry that does not know that
# question (tehas-app/tehas-factory#6108), and the law of a
# ticket beside a change whose tickets are not all given, and the law of a
# ticket with more changes than its first page gives. A law absent by
# name is named on the error stream and falls the step
# (tehas-app/tehas-factory#5533, tehas-app/tehas-factory#5243,
# tehas-app/tehas-industry#3100). The laws of the agent's road are ignored
# ones, so that no run without the staged release calls them green; they are
# asked for here by their module and each checked by name: the agent's write,
# and the edit, the close and the open of a change on a token of issues write
# alone and of pull requests write (tehas-app/tehas-factory#5661). So is the
# law of a project named like .github, whose token rides the shipped entry
# (tehas-app/tehas-plugin-github#310). The law of the memory a ready host
# keeps starts the program itself on the staged release, asked for by its
# name too (tehas-app/tehas-factory#5897). The laws are asked for by
# module; the lists below name each that must have run, so a module renamed
# or a law gone is red. Every ignored law that asks for the staged release
# has to stand in them: a law of console/xtask/src/tag/tests.rs reads the
# tree and is red for one that does not.
set -u
stage=${1:?usage: scripts/pinworld-laws.sh <staged release dir>}
# The script stands among the tools of the head and names its own root,
# so the step runs the same from wherever it is called from.
cd "$(dirname "$0")/.." || exit 1
laws=$(mktemp)
trap 'rm -f "$laws"' EXIT
# The laws of the person rule run beside the rig laws, each by name.
person=host::person_laws::laws
road=host::agent_road_laws
memory=a_staged_child_keeps_no_memory_of_the_compiler
agent=$road::an_agents_write_leaves_the_pinned_component_under_its_own_word
# The laws of the readers stand on the staged component alone, so they run
# alone: no other law's fall may cancel them before they speak.
TEHAS_PINWORLD_DIR="$stage" cargo nextest run --locked \
  --manifest-path console/Cargo.toml -p tehas-adapter --no-tests fail --run-ignored all \
  host::plugin_laws_tests::the_published_component_names_a_whole_address_where_the_readers_look \
  host::plugin_laws_tests::the_staged_component_answers_a_texts_files_from_the_text_alone \
  host::plugin_laws_tests::the_published_component_answers_a_tickets_marks_over_the_whole_window \
  host::plugin_laws_tests::the_published_component_narrows_the_open_work_by_marks_and_a_kind \
  host::plugin_laws_tests::the_published_component_narrows_the_changes_by_marks_and_numbers \
  >"$laws" 2>&1
rc=$?
cat "$laws"
if [ "$rc" != 0 ]; then
  echo "a law of the readers fell on the staged release, or the tree does not build: see above" >&2
  exit "$rc"
fi
for law in \
  host::plugin_laws_tests::the_published_component_names_a_whole_address_where_the_readers_look \
  host::plugin_laws_tests::the_staged_component_answers_a_texts_files_from_the_text_alone \
  host::plugin_laws_tests::the_published_component_answers_a_tickets_marks_over_the_whole_window \
  host::plugin_laws_tests::the_published_component_narrows_the_open_work_by_marks_and_a_kind \
  host::plugin_laws_tests::the_published_component_narrows_the_changes_by_marks_and_numbers; do
  if ! grep -qE "PASS.*${law}[[:space:]]*$" "$laws"; then
    echo "the law of the readers did not run: it skipped, or it is absent: $law" >&2
    echo "  put it back; if it was renamed or taken out on purpose, change its name in both lists" >&2
    exit 1
  fi
done
TEHAS_PINWORLD_DIR="$stage" cargo nextest run --locked \
  --manifest-path console/Cargo.toml -p tehas-adapter --no-tests fail \
  --run-ignored all a_staged_child "$road::" "$person::" the_published \
  host::pinworld_laws host::credential_laws host::pinworld_downloads >"$laws" 2>&1
rc=$?
cat "$laws"
if [ "$rc" != 0 ]; then
  echo "a law of the pinned component fell, or the tree does not build: see above" >&2
  exit "$rc"
fi
missing=0
for law in "$agent" "$memory" \
  a_staged_child_answers_the_credential_port_from_its_own_desk \
  a_staged_child_whose_folder_stays_ends_without_success \
  a_staged_child_serves_the_longest_names_whole \
  host::credential_laws::the_app_call_ends_at_its_facts_over_the_rig \
  host::credential_laws::the_group_call_ends_at_its_bool_over_the_rig \
  host::credential_laws::the_mint_call_ends_at_its_token_over_the_rig \
  host::credential_laws::the_sign_in_call_ends_at_its_person_over_the_rig \
  host::credential_laws::the_made_app_call_ends_at_its_figure_over_the_rig \
  host::credential_laws::the_installation_row_names_a_repository_whose_name_holds_a_dot \
  host::credential_laws::an_entry_that_lacks_the_row_of_one_call_holds_the_adapter \
  host::pinworld_downloads::every_shipped_download_row_leaves_bare_or_fails_closed \
  host::pinworld_downloads::a_download_is_fetched_behind_a_gateway_under_the_word_its_row_names \
  host::pinworld_downloads::the_lent_token_rides_the_factory_rows_on_the_direct_road_and_no_further \
  host::pinworld_downloads::a_foreign_owner_and_name_is_refused_on_the_shipped_rows_direct_and_behind_a_gateway \
  host::pinworld_downloads::the_attach_caller_brings_a_published_attachment_down_over_the_sockets \
  host::pinworld_downloads::a_planted_token_reaches_no_request_and_no_file \
  host::pinworld_downloads::a_site_that_sends_slowly_ends_with_the_host_s_words \
  "$road::a_cycle_a_turn_and_a_session_are_served_the_checks_and_the_runs" \
  "$road::a_merge_that_leaves_the_branch_names_it" \
  "$road::an_agents_edit_of_a_change_goes_by_the_issues_route_with_issues_write_alone" \
  "$road::an_agents_close_of_a_change_goes_by_the_issues_route_with_issues_write_alone" \
  "$road::with_pull_requests_write_an_agents_edit_and_close_take_the_pull_route_alone" \
  "$road::an_agents_open_of_a_change_is_refused_with_issues_write_alone" \
  host::pinworld_laws::the_mint_ends_whole_on_the_answer_as_github_gives_it \
  host::pinworld_laws::a_project_named_like_dot_github_gets_its_token_through_the_shipped_entry \
  host::pinworld_laws::the_app_ends_on_the_component_s_facts_and_the_host_s_account \
  host::pinworld_laws::the_group_answer_is_the_component_s \
  host::pinworld_laws::the_sign_in_ends_with_the_person_behind_their_token \
  host::pinworld_laws::the_made_app_ends_with_its_key_and_its_client \
  host::pinworld_laws::the_standing_call_goes_whole_under_the_factory_token \
  host::pinworld_laws::a_used_up_limit_ends_every_credential_call_with_its_time \
  host::pinworld_laws::a_used_up_limit_at_the_exchange_never_calls_the_code_unspent \
  host::credential_laws::the_direct_path_still_answers_the_app_from_the_component \
  host::credential_laws::the_typed_client_walks_the_upstream_row_end_to_end \
  host::answer_laws::the_published_documents_give_a_foreign_node_as_its_stub_alone \
  host::plugin_laws_tests::the_published_component_lists_a_target_with_a_closer_of_another_repository \
  host::plugin_laws_tests::the_published_component_reads_a_limit_with_its_time \
  host::plugin_laws_tests::the_published_component_tells_an_app_from_a_person_of_its_name \
  host::plugin_laws_tests::the_published_component_names_nobody_for_an_editor_that_is_gone \
  host::loaded_tests::the_published_component_starts_the_adapter_host \
  host::loaded_tests::the_published_entry_plans_the_five_credential_calls \
  host::loaded_tests::the_published_table_names_no_credential_call \
  host::pinworld_laws::the_installed_list_answer_ends_the_app_not_unread \
  host::pinworld_laws::an_equal_that_refuses_ends_the_mint_unread \
  host::pinworld_laws::the_group_and_the_made_app_end_forbidden_on_the_two_refusals_alone \
  host::pinworld_laws::a_host_read_call_that_asked_nothing_ends_told_never_unread \
  host::pinworld_laws::a_request_the_gate_refused_ends_as_the_plugin_reports_not_unread \
  host::pinworld_laws::no_installation_ends_the_app_installed_nowhere \
  host::pinworld_laws::an_app_installed_here_is_unread_when_the_bots_row_proves_no_id \
  host::pinworld_laws::an_app_installed_nowhere_is_unread_when_the_bots_row_proves_no_id \
  host::pinworld_laws::an_account_github_does_not_know_is_refused \
  host::plugin_laws_tests::the_published_component_of_3_1_0_serves_each_method_it_added_but_the_draft \
  host::plugin_laws_tests::the_published_component_reads_a_queue_with_a_part_of_another_repository \
  host::plugin_laws_tests::large::the_published_component_stops_the_pull_requests_at_a_time \
  host::plugin_laws_tests::large::the_published_component_lists_one_mark_by_the_marked_document \
  host::plugin_laws_tests::large::the_published_component_searches_marks_in_parts_under_a_long_name \
  host::plugin_laws_tests::large::the_published_component_searches_the_plain_words_of_a_title \
  host::plugin_laws_tests::large::the_published_component_asks_a_refused_list_in_smaller_pages \
  host::plugin_laws_tests::large::the_published_component_behind_an_older_gateway_keeps_the_first_answer \
  host::plugin_laws_tests::large::the_published_component_asks_the_open_work_by_label_and_behind_an_older_gateway_without \
  host::plugin_laws_tests::large::the_published_component_reads_a_ticket_beside_a_change_whose_tickets_are_not_all_given \
  host::plugin_laws_tests::large::the_published_component_reads_a_ticket_past_the_first_page_of_its_changes \
  "$person::the_added_part_goes_whole_under_the_person" \
  "$person::the_code_host_facts_go_whole_under_the_person" \
  "$person::the_filed_ticket_goes_whole_under_the_person" \
  "$person::the_ticket_edit_goes_whole_under_the_person" \
  "$person::the_applied_step_goes_whole_under_the_person" \
  "$person::the_set_target_goes_whole_under_the_person" \
  "$person::the_edited_target_goes_whole_under_the_person" \
  "$person::the_merge_goes_whole_though_no_caller_stands_yet" \
  "$person::the_proposal_keeps_all_nine_of_its_rest_rows" \
  "$person::the_board_item_is_refused_whole_where_its_documents_fall" \
  "$person::the_what_is_is_refused_whole_on_its_one_stored_row" \
  "$person::the_filed_by_is_refused_whole_where_the_account_row_falls" \
  "$person::the_search_word_refuses_the_step_whole_too" \
  "$person::the_person_me_leaves_the_document_and_goes_on_the_row" \
  "$person::the_factory_me_still_asks_the_viewer_over_the_document" \
  "$person::a_planted_stored_row_refuses_the_method_whole" \
  "$person::the_two_user_rows_keep_their_own_call_in_both_orders" \
  "$person::a_planted_row_from_the_wire_refuses_the_method_whole" \
  "$person::a_person_row_with_vars_or_keys_refuses_the_method_whole" \
  "$person::the_person_me_goes_whole_on_its_person_row_alone"; do
  if ! grep -qE "PASS.*${law}[[:space:]]*$" "$laws"; then
    echo "the law of the rig is absent from the run: $law" >&2
    echo "  put it back; if it was renamed or taken out on purpose, change its name in this list" >&2
    missing=1
  fi
done
if [ "$missing" != 0 ]; then
  exit 1
fi
echo "every law named above ran green on the staged release"
