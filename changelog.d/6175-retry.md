### Changes

- Nothing that an issue left on the host is touched while a container may still work in it. The poll starts no cycle until docker says that no container of the issue is left: the issue stays ready, and the next poll looks again. A start by hand ends with 78 and says that it was docker. Before, a retry moved the workspace first, and went on where the container could not be removed.
- The end of a cycle asks docker once, before the first thing goes. Where docker does not say that the container is gone, the workspace, the tree that a retry moved aside, the state, the images, the scratch and the build output all stay, and the poll's sweep removes them later.
