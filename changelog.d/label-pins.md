### Changes

- `tehas setup` pins the granting labels it makes on the adapter's host in `~/tehas/state/labels`, as `tehas labels` does. A fresh setup on that road made the labels and left no pins, so the dispatcher counted no `tehas:ready` and no other granting label until a person ran `tehas labels`. A read of the labels that the adapter refuses now stops the step and says so.
- With an upstream named, `tehas labels` makes no label: the industry makes them and then runs it on the host. It names each label missing from the repository and pins the granting labels it finds. On every road, a read of the labels that fails now fails `tehas labels` and pins nothing, where it went on and could write a file with no pins.
- The pages say who pins the labels: `tehas setup`, `tehas labels`, or the industry through `tehas labels`. The poll never pins; with no pins it says so on every poll, whatever room it has.

### Adopter action

If the dispatcher's log says `no label pins in state/labels: run tehas labels`, run `tehas labels` as the tehas user.
