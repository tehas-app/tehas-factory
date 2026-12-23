### Changes

- A write whose connection to the upstream broke during its first send, after a part of it had left, was recorded as not sent, and could be sent once more without a look at what had come of it. It is now recorded as maybe sent, and a read settles it first, as for any write that may have gone out.
