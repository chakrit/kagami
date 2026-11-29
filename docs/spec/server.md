# Server protocols

Status: draft

chakrit, 2026-11-29: "well if we're going async there's no point to not use the best
protocol available no? however we don't want to force tls-handling headaches for
operators/devs in setups where it's not easy to get one". Earlier the same day: "ah i
think we need http/2".

## Listening address

The server listens on loopback (`127.0.0.1`) by default; `--listen <addr:port>` makes it
listen elsewhere, for example to share one instance (chakrit, 2026-11-29: "loopback and
--listen is fine"). With no authentication, the listening address is what limits who
can use it.

## Toward tools

- Plain HTTP by default, with no certificate to set up.
- The plain port serves both HTTP/1.1 and HTTP/2 with prior knowledge (h2c), detected
  per connection, so a client that speaks HTTP/2 gets it and every other client gets
  HTTP/1.1.
- TLS is optional: when the operator configures a certificate and key, the server also
  offers HTTP/2 through ALPN. Kagami never requires TLS.

Checked 2026-11-29: none of cargo, npm, pip or uv sends HTTP/2 with prior knowledge
over plain HTTP by default. Cargo asks libcurl for HTTP/2, which falls back to HTTP/1.1
on `http://`; npm, pip and uv send HTTP/1.1 (from their source, not documented). So
HTTP/2 traffic to kagami comes mainly with TLS; h2c serves clients that opt in.

## Authentication

None on the kagami server. chakrit, 2026-11-29: "for kagami server we probably don't
want any authenticaiton. trust-based all the way, (except for where tis' needed like on
mirros/upstreams etc.)". Credentials exist only toward upstreams and mirrors that need
them ([`config.md`](config.md)).

## Toward upstreams

Upstream requests use HTTP/2 wherever the registry offers it, multiplexing many small
requests over one connection. This matters most for cargo's sparse index, where an
install makes hundreds of small index requests.
