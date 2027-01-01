### Changes

- The manual says which command is the gate of a cycle: `verify.fast` and `verify.full` of the product's `.pi/work.json`. No cycle of 2.4 runs `.pi/verify-cmd`, `.pi/verify-cmd-full`, `.pi/verify-cmd-fast` or `.pi/smoke-cmd`, which 2.3 ran. They stay for a person, and `tehas check-product --sandbox` runs `.pi/smoke-cmd`.

### Adopter action

- Look whether `.pi/work.json` of each product names `verify.full`, and `verify.fast` if you want a quick check first. Put the command of `.pi/verify-cmd-full`, or of `.pi/verify-cmd`, there. Without a `verify.full` the last check of each cycle is red. Keep `.pi/verify-cmd`: where it, `package.json` and `Cargo.toml` are all missing, a cycle parks at its start. It worked when `tehas check-product` has a line `gate` that begins with `.pi/work.json verify.full:`.
