### Changes

- These calls end by their time limit, also when the program that they started left another one running: the questions to the attachment checker about an issue's files (not the fetch of them), the check of the slice, the questions that an image answers for itself, the removal of a cycle's container, what the egress proxy asks docker, the cleaner's lists of containers and images, and what `tehas stop` asks docker and systemctl.
- These calls of docker had no limit and have one of two minutes: the network and the images of a preview, the image of the index and the labels that `tehas dev` and `tehas plan` read. In the cleaner two lists have the ten minutes of its others.

### Adopter action

`TEHAS_SLICE_WAIT` is read as whole seconds, at least 1. Where it is set to something else, such as `10s` or `0`, change it or take it out: the check of the slice has no answer otherwise and neither a cycle nor a session starts.
