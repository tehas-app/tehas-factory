### Changes

- The workspace of a cycle and the clone of `tehas dev` have the address of the product without a login that stands in the address of the checkout. git in a container gets its login from the helper of the factory.

### Adopter action

- **Only if the address of your product checkout has a token or a password in it.** These steps need no update: do them on 2.3 too, they are the whole cure there. `git -C ~/tehas/repos/<name> config --get remote.origin.url` prints the address; the folder is another one where `TEHAS_WORK_REPO` is set. Each workspace and each clone of `tehas dev` that was made before this version has that address in its git configuration, and its container could read it there. If there is a token or a password between `://` and the `@` before the name of the host:

  1. Take it out: `git -C ~/tehas/repos/<name> remote set-url origin <the address without it>`.
  2. Replace that token or password where you made it, so that the old one opens nothing any more. The update changes no clone that is there already, and this step is what makes the old address worthless in each of them. Look once for what was written before, as the manual of 2.4 says on its page "The host", under "What the mask reads". The workspaces in `~/tehas/work`, those that a retry set aside among them, keep it until the factory removes them. The clones of `tehas dev`, `~/tehas/dev/<name>`, are kept for good, but for those of a disposable session, and the container of a session could read it there too: take it out of each with `git -C ~/tehas/dev/<name> remote set-url origin <the address without it>`. Who pushes or fetches by hand from such a clone then needs a login of their own for git, as the address has none any more.
  3. Run `git -C ~/tehas/repos/<name> fetch origin`. It worked when it ends without an error. If git asks for a login or is refused, give it the new one by a credential helper of git, not in the address.
