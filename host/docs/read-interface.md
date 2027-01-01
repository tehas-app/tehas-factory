---
title: The read interface
description: "How a program reads a factory over HTTPS: switching it on, the first read, a proxy in front, and what the interface does not promise."
---

# The read interface

A program outside the host can ask a factory how it is doing: its state, the queue, what
ended, the events, the runs of the last 30 days and their logs, masked. It gets plain JSON
over HTTPS. The interface is read only: no request changes anything.

It is off until you switch it on, and it answers only a request that carries one of its keys.

**It is new in 2.4.** One of us tried to break into it for about an hour, on v2.4.0-alpha.7, and
found no way through. Nobody from outside has tried, as far as we know. So use keys that you
can lose, with few rights and a short end date, and let nobody reach the port who does not
have to:

- **A factory on a host of its own:** leave the port on the loopback address, and come to it
  through a tunnel.
- **A factory behind an industry:** the industry reads it over the bridge between them, and sets
  the address for that itself. Lead port 8083 on from there to no other network.

| To read about | Page |
| --- | --- |
| The routes, their parameters, the refusals | [The contract](/contract#read-interface) |
| Keys: rights, dates, taking one out | [tehas read-key](/tools-control#tehas-read-key) |
| The certificate: renewing it, the steps after a restore | [tehas read-cert](/tools-control#tehas-read-cert) |
| The server: its two parts, its bounds, when it closes the port | [tehasbot read serve](/tools-tehasbot#tehasbot-read-serve) |
| Whether it is well | `checks.read` in [the health file](/tools-health#tehasbot-health) |

## Switching it on

On the host, as the tehas user:

1. Add this line to `~/.config/tehas/env`:

   ```
   TEHAS_READ_SERVER=on
   ```

2. Start the server. It makes its first certificate itself, and waits until the system calls
   its clock synchronised (`timedatectl`) before it opens the port:

   ```
   systemctl --user enable --now tehas-read.service
   ```

3. Make a key for one reader, with the rights that it needs and no more:
   [what each right shows](/tools-control#what-each-right-shows). The key is given once. This
   puts it into a new file that only you can read, and not into the history of the shell. A
   `key.txt` that is there already would keep its old rights, so remove it first:

   ```
   (umask 077; tehas read-key make --name dashboard --rights status,events --json |
     jq -er '"Authorization: Bearer " + .key' > key.txt)
   ```

4. Give the reader the certificate. It is no secret, but it must come to the reader on a way
   that you trust, such as SSH, and not over the port itself:

   ```
   tehas read-cert show --json | jq -er .current.certificate > factory.pem
   ```

   `jq` ends with 1 while there is no certificate yet, and the file then holds only `null`: the
   server makes the certificate once the clock is good, so run it again after that.

The server listens on port 8083 of the address in `TEHAS_HOST_ADDR`. When that is unset it is the
loopback address, which programs on the host alone can reach: read
[who can reach the port](#who-can-reach-the-port) before you set another.

## The first read

A reader trusts this one certificate and no authority. Its name is `tehas-read`, whatever the
address of the host is. With curl on the host itself:

```
curl --cacert factory.pem --resolve tehas-read:8083:127.0.0.1 \
  -H @key.txt https://tehas-read:8083/v1/status
```

`key.txt` holds the line `Authorization: Bearer <key>`. A key in an argument can be seen by every
account of the machine.

- A program can compare the **pin** instead, the SHA-256 of the certificate's public key, which
  `tehas read-cert show` prints. Then it need not look at the name or an authority. It must
  compare before it sends its key.
- When the certificate is another one than the reader knows, it stops and tells a person. It
  does not take the new one by itself, and it does not go on without a check, as `curl -k` does.
- 401 with `no-key` means that the key is missing, wrong or taken out: the answer does not say
  which. 401 with `key-ended` means that its end date has come: make a new one. 403 with
  `no-right` names the right that the key lacks.
- One request goes over a connection, and the server closes it.

## Who can reach the port

| `TEHAS_HOST_ADDR` | Who can connect |
| --- | --- |
| unset, or the loopback address | Every account and program of the host, and nobody else |
| A private address of the host | Everybody on that network, and the containers of the host |
| `0.0.0.0`, which an industry sets in its factories | Everybody on each network that the factory's machine is on |

**The setting is not this port's alone.** With it the dashboard moves to the same address, on port
8080, and it asks nobody to sign in. So do the router of the previews, 8081, and
[the MCP server](/mcp-server), 8082. The plugins' gate moves with it too, on port 8095. To reach
the read interface alone from elsewhere, leave the setting as it is and use a tunnel, such as
`ssh -L 8083:127.0.0.1:8083 <host>`, or [a proxy on the host](#a-proxy-in-front).

**Do not open the port to the internet.** The keys hold there too, but a flood of connections
from many addresses can keep out a reader who has not read before, for as long as it lasts.
Let the readers come over a private network or a tunnel.

**Work containers are strangers too.** With `TEHAS_HOST_ADDR` set to an address of the host, a
container of a cycle can connect to the port by default. It has no key and reads nothing, but it
can take places that are meant for strangers. `TEHAS_EGRESS=on` closes that way: see
[where a container may connect](/host#where-a-container-may-connect).

## A proxy in front

A proxy passes the connection on unopened, or it ends TLS and speaks TLS to the factory again. Let
it take no plain HTTP from the readers: a reader that asks by `http://` has sent its key in the
clear, also when the answer is only a redirect. In the examples `<address of the host>` is the
address in `TEHAS_HOST_ADDR`. While that is unset it is `127.0.0.1`, and the proxy must run on the
host itself.

### Passing TLS through

This is the better way: the reader checks the factory's own certificate, and the proxy sees
no key and no answer. With nginx and its `stream` module:

```
stream {
    server {
        listen 8443;
        proxy_pass <address of the host>:8083;
    }
}
```

The reader asks for `https://tehas-read:8443` at the address of the proxy, with the same
`factory.pem`.

### Ending TLS at the proxy

The proxy has a certificate of its own, for a public name. It must know the factory's
certificate and the name to expect. With Caddy:

```
{
    auto_https disable_redirects
}

factory.example.org {
    reverse_proxy https://<address of the host>:8083 {
        transport http {
            tls_trust_pool file /etc/caddy/factory.pem
            tls_server_name tehas-read
        }
    }
}
```

- The proxy sees every key and every answer. Run it only where you would keep the keys.
- Never use `tls_insecure_skip_verify`: the proxy would then hand the keys to whoever answers.
- `auto_https disable_redirects` keeps Caddy from redirecting on port 80. It may still open that
  port for a moment to get its own certificate.
- To the factory all readers come from the proxy's address, so a flood through the proxy can
  keep out all of them.

**A renewal behind such a proxy.** Caddy reads `factory.pem` only when it loads its configuration,
and a file that changed is no change to it, so each reload needs `--force`:

1. `tehas read-cert make`, and add the new certificate to the file that the proxy has:

   ```
   tehas read-cert show --json | jq -er .next.certificate >> factory.pem
   ```

2. `caddy reload --force` with your configuration. The proxy now trusts both.
3. `tehas read-cert switch --to <the pin that make gave>`, and see that a read through the proxy works.
4. Write the file anew with `.current.certificate`, as at the start, and `caddy reload --force` again.
   Until then the proxy trusts the old certificate too.

**After somebody may have got into the server's container** the proxy must never trust both, so
leave out steps 1 and 2 above. Take [the steps for that](/tools-control#tehas-read-cert) first, up
to and with their `switch`. Then do step 4 at once, before you start the server again and before
you make new keys: only after the switch is `.current.certificate` the new certificate.

## What it does not promise

- **The mask is a net for accidents and no wall.** It hides the secrets and names that the
  host knows, and known forms of tokens. It misses a secret in another form, one that was cut in
  pieces, and one that nobody told it of, such as a password in a setting that is not made for
  one. A key with `logs` gives the free text of the models and their tools: give it only to who may read the repository.
- **A secret added later is hidden only after a restart** of `tehas-read.service`. [The health file](/tools-health#tehasbot-health) warns until then, but for a file that
  another settings file reads in. What was sent
  cannot be called back.
- **The text in the answers was written by strangers and models**: titles, events, logs. A
  reader takes it as data and never as instructions.
- **A flood can keep readers out** while it lasts. The factory's work goes on.
- **An old state is noticed only when it is more than an hour old.** A home that is restored
  from a younger copy opens the port by itself, and a key that was taken out since can work
  again. So take [the steps after a restore](/tools-control#tehas-read-cert) each time.
- **Whoever gets into the server's container** can read the logs without the mask, the hashes of
  the keys and the certificate's private key. The same page has the steps for that.

## Switching it off

Take the line out of `~/.config/tehas/env`, or say `off`: the server closes its port within about
a minute. To close it at once, run `systemctl --user disable --now tehas-read.service`. Keys and the
certificate stay, and work again when it is switched on. When that is more than an hour later,
the port stays shut until [`tehas read confirm`](/tools-control#tehas-read-cert).
