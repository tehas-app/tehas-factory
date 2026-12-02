### Changes

- install.sh reads the old control issue under the dispatcher's hold, before it copies any program of the new release, and carries a live pause to the host pause flag, saying so; `tehas resume` lifts a carried pause. The read has its once per host: the marker of the read stands whether or not a pause was found, so a second install reads nothing. An issue that is not there, and a setting that names no issue, can hold no mark: they are marked and passed over, so a deleted issue never blocks updates. A read that fails stops install.sh with 69 and writes the host pause flag first (fail closed): nothing is copied, so the old programs and the old dispatcher, which still honours the labels, stay in place and no new cycle starts; the next run reads again.

### Adopter action

After updating, check `tehas status`: a pause left only on the old control issue is carried to the host flag, and `tehas resume` lifts it when the host should work. If the update stopped with 69, fix the network or the token and update again, or let the host skip the read by making the marker of the carry's once by hand: an empty `state/pause-carried` file in the state directory, mode 0600, as the carry writes it. Run `tehas resume` after checking.
