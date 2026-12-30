### Changes

- The start of a cycle no longer waits for a program that docker left running: what it asks docker about the image, and the removal of a container that is left, end at their time limit (#6106).
- `tehas init-product` looks for its branch on the host for two minutes at most, and does not push when that look was late or cut off (#6106).
