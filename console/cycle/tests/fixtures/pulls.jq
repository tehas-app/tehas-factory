# The bot's pull requests on branch $head of $repo, one page of GitHub's
# GraphQL answer, from $prs as gh's list gave them. The viewer is the bot,
# and so is every pull request's author; the repository's id is 111.
($prs | map(select(type == "object" and ((.headRefName // $head) == $head)))) as $on
| {data: {viewer: {databaseId: 903}, repository: {databaseId: 111, nameWithOwner: $repo,
    pullRequests: {totalCount: ($on | length),
      pageInfo: {hasNextPage: false, endCursor: null},
      nodes: ($on | map(. as $p
        | ($p.url | capture("/pull/(?<n>[0-9]+)/?$").n | tonumber) as $no
        | ($p.createdAt // "2000-01-01T00:00:00Z") as $at
        | ($p.state // "OPEN") as $state
        | {number: $no, title: ("pull " + ($no | tostring)), url: $p.url,
           state: $state, isDraft: ($p.isDraft // false), isCrossRepository: false,
           headRepository: {databaseId: 111, nameWithOwner: $repo},
           headRefName: $head,
           headRefOid: "0123456789abcdef0123456789abcdef01234567",
           baseRefName: "main", baseRefOid: "a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0",
           mergeable: "MERGEABLE", mergeStateStatus: "CLEAN",
           createdAt: $at, updatedAt: $at, lastEditedAt: null,
           mergedAt: (if $state == "MERGED" then $at else null end),
           closedAt: (if $state == "OPEN" then null else $at end),
           additions: 0, deletions: 0, changedFiles: 0,
           author: {login: "tehas-bot[bot]", databaseId: 903},
           editor: null, mergedBy: null, mergeCommit: null,
           renames: {nodes: []},
           labels: {totalCount: 0, nodes: []},
           closingIssuesReferences: {totalCount: 0, nodes: []},
           body: ($p.body // "")}))}}}}
