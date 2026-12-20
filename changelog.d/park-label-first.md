### Changes

- The issue of a cycle that stopped no longer ends up with neither `tehas:running` nor `needs-human-attention` when GitHub does not answer a label change. `needs-human-attention` now goes on before `tehas:running` comes off, and an issue that kept `tehas:running` is parked by the next poll. `tehas stop` puts `needs-human-attention` on a parked issue that lacks it before it takes `tehas:running` off, and leaves `tehas:running` on when it cannot. The dispatcher keeps the same order when it parks an issue. An issue that lost its label before this version does not get it back by itself: add the label by hand, or apply `tehas:ready` to retry.
- The log of a cycle says why a label change or a comment failed, for example `timed out before sending`.
- A cycle's start says that it removed a container of an earlier cycle only when there was one. Docker 29 made it say so at every start.
