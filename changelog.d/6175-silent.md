### Changes

- `tehas stop <issue>` stops and removes nothing where systemd or docker does not answer when it asks what is at work. It took no answer for "no unit" and "no container", so it could say that there was nothing to stop, or remove a workspace while the container still worked in it. It says which of them did not answer now, and ends with 1. As before, a container that docker does not remove after that is named, the rest of the leftovers still goes, and the command ends with 1.
