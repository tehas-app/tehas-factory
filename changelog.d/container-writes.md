### Changes

- The list of what a container may ask of the code host through `forge.sock` is shorter: a method that no command in a container uses, and none is planned to, is off it and refused as `forbidden` with nothing sent. Every `gh` and `tehas-forge` command works as before.

### Adopter action

None, unless a program of your own asks `forge.sock` by itself: a method that no command uses may be refused now, and a pull request is merged with `merge-as` alone.
