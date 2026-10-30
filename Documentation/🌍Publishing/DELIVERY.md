# Delivery — PLUGIN.DNSSD

How it is built, tested and shipped, and where it lands.

← [Publishing](INDEX.md) · [Wiki home](../README.md)

## Build

- **No Dockerfile of its own.** `apk-dnssd` is built into the shared plugin image `apk-plugins:local` by `PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile` (`cargo build --release --locked --bins --keep-going` over the `DISCOVERY.Engine/SRC` workspace, of which `SRC/` is a member). A crate that fails to compile becomes a sleeping stub listed in `/usr/local/bin/FAILED`. `config.ini` is compiled in.

## Test

By hand, before a push — nothing runs it automatically:

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-dnssd
```

`python3 .apk.scripts/smoke.py PODS/POD.THICK/PLUGINS/PLUGIN.DNSSD` writes [SMOKE.md](../%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md).

## Ship

- **Where it lands:** container `Plugin-DNSSD` in the compose project `apk-audio`, host networking (mDNS needs the LAN), started by DockTor when a node declares the `discovery` role; `DISCOVERY.Engine/Docker/docker-compose.yml` `include:`s `Docker/docker-compose.yml`.
- **No port, no volume** beyond the shared log and OUI-cache volumes. It browses only and never announces.
- **Live URL:** none; it is reached through the bus.
- **Source:** pushed with the monorepo's `.apk.scripts/deploy_all.py`.

## Not automated

- The monorepo CI builds and tests nothing here (`.github/workflows/ci.yml` only deploys the website).
- No registry: the image is built on each bench.
- What the browse finds on a real LAN is checked by hand.
