# The narrower gh console/tests/preview/mod.rs gives stub_gh(): it answers
# the repository, the list of open pull requests and one pull request, and
# holds a call about one pull request while fx/slow is there, fx/held
# included. The sweep tmp cases need it rather than the full gh: no paging,
# no gh-down, and an api -X call falls through.

if [ "$1 $2" = "api repos/acme/widget" ]; then echo "{\"full_name\":\"Acme/Widget\"}"; exit 0; fi
[ ! -e "$T/fx/slow" ] || { : >"$T/fx/held"; for _ in $(seq 200); do [ ! -e "$T/fx/go" ] || break; /bin/sleep 0.05; done; }
case "$1 $2" in "api graphql") "$T/bin/gh-verdict" "$@" ;;
  "api repos/acme/widget/pulls?"*) cat "$T/fx/pulls.json" ;;
  "api repos/acme/widget/pulls/"*) cat "$T/fx/pull-${2#repos/acme/widget/pulls/}.json" ;;
esac
