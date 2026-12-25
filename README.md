# APK:plugin:DNSSD

**Documentation:** [Manual](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/MANUAL.md) · [Contracts](Documentation/%F0%9F%A4%9DStandards%20and%20Protocols/CONTRACTS.md) · [Character](Documentation/%F0%9F%8F%9BPhilosophy/CHARACTER.md) · [Development ideas](Documentation/%F0%9F%92%A1Notes%20and%20Ideas/DEVELOPMENT-IDEAS.md)

DNS-SD continuous browse, one container.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it `extends:` the `plugin-host` service in `PODS/POD.THICK/DISCOVERY.Engine/Docker/plugin-base.yml` and runs one binary from the shared `apk-plugins:local` image (target `plugins` of `DISCOVERY.Engine/Docker/Dockerfile`) |
| **Container** | `Plugin-DNSSD`, compose project `apk-audio`, `network_mode: host` (mDNS needs the LAN) |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.discovery.DNSSD.git) — crate `apkaudio-dnssd`, bin `apk-dnssd`; a member of the `DISCOVERY.Engine/SRC` Cargo workspace |
| **Profile** | `discovery` |
| **Talks to** | the broker; mDNS on the LAN (browse only, never announces) |
| **Module token** | `dnssd` |

`src/bin/apk-dnssd.rs` is one line: `apk_plugin_runner::main!(token = "dnssd", …, run = [run_browse_agent])`.
The runner (`DISCOVERY.Engine/SRC/RUNNER`) owns the broker session's config
publication, last will, telemetry, self test and watchdog; the agent returning
(mDNS daemon or meta-browse refused) exits the container so Docker restarts it.
It was a thread in the old orchestrator's discovery worker and replaced the
retired discovery:MDNS stub; moved into its own container by PLAN-3316.01.

**Wiki:** [Documentation/README.md](Documentation/README.md) — principles (with the code that keeps each), architecture, delivery.

## What it does

`run_browse_agent` (`src/lib.rs`) browses the meta-service
`_services._dns-sd._udp.local.` to learn every advertised service **type**, then
browses each type, and publishes every resolved instance — every service any
box on the LAN advertises. Nothing is filtered by type.

Two views of the same browse:

* **per service** — the attribute topics the Discovered table draws;
* **per host** — one presence document per machine (joined on hostname), so a
  Mac advertising eight services is one device, not eight. A host goes inactive
  only when its **last** service is removed.

## What it publishes

| Topic | Kept? |
|---|---|
| `APK.audio/System/Protocols/dnssd/Device/{service_type}/{instance}/{key}` — `service_type`, `instance`, `hostname`, `addresses`, `mac`, `vendor`, `port`, `txt` (a JSON object, `{}` when empty), `status`, `last_online` (`-1` while resolving), `online_since` | **no** — QoS 0, retain clear; restated every **120 s** |
| `APK.audio/System/Protocols/dnssd/Agent/state` (+ its `agent_state` leaves) — `listening` / `unavailable` with a reason | **no** — restated every **30 s** |
| `APK.audio/Discovery/dnssd/{deviceId}` presence document per host, and `presence_topic` + identity leaves beside each service row | retained (`apk_plugin_runner::presence`) |
| `APK.audio/System/Protocols/dnssd/config`, `/status`, `/host`, `incoming/api`, `incoming/state`, `incoming/telemetry`, `outgoing/selftest` | as the runner sets them |

`{service_type}` and `{instance}` have the `.local.` domain stripped and pass
through `sanitize_segment`. The host's presence id moves from the hostname to
the MAC (read from a SLAAC IPv6 address) once one arrives, and the hostname id
is retired. `device_class` is derived from the service types — `Printer`,
`Media Player`, `Audio Interface`, `Workstation`, else `Network Host` — and the
`model` only from a TXT key that states one (`md`, `model`, `ty`, `usb_MDL`),
never the hostname.

It subscribes to nothing.

## Nothing this agent publishes is kept

Every discovery topic goes out at **QoS 0 with the retain flag clear** — the one
combination MQTT offers that the broker neither stores on the topic, nor queues
for an absent subscriber, nor writes to its persistence file. A discovery
announcement describes what is on the network *now*; retained, it goes on
describing a service that stopped advertising, and the agent that would correct it need not be running.

**Stopping is the retraction.** No empty-retained-payload delete is published —
a removed service leaves the restate register and so leaves the bus.
The one exception is the agent's own first account of itself: before saying
`Agent/state`, `detail` and `interface` unkept, it publishes an empty retained
payload on each (`forget`), deleting whatever an older agent kept there, so a
stale retained interface cannot outlive it.

### The restate timer is load-bearing

mDNS resolution is an *event*, and this is the chattiest tree here — every service any box on the LAN advertises. Retained, the broker became the permanent archive of everything that ever briefly appeared. Publishing only on that event would put the picture on the bus once
and leave it invisible to every subscriber that connected afterwards. So every
field is written on every resolution, and the full set is restated from values
already in hand every **120 s** (`RESTATE`) — two minutes, not thirty seconds,
since PLAN-3386.01: at 30 s the picture was 624 topics twice a minute, 45 % of
the live bus with nothing changed. 120 s stays inside the five minutes after
which nothing unverified is trusted. The small `Agent/state` line keeps its 30 s
beat (`STATE_RESTATE`). Both clocks are checked on the event path too, so a LAN
chatty enough never to let the receive time out still restates on schedule.

| | |
|---|---|
| A fresh subscriber | has the full picture within 120 s (the agent state within 30 s) |
| A service that leaves | stops being restated; nothing to clear |
| While the agent is down | the tree is **empty** |

Presence (`Discovery/dnssd/{id}`) and the `config.ini` publication stay
retained: both belong to `apk-plugin-runner`, are shared with every plugin, and
presence is what says a device has *gone* rather than merely gone quiet.

The test `nothing_this_agent_publishes_is_kept` (`src/lib.rs`) enforces this at
the source — one publish call in the crate, and it is `say`;
`a_steady_picture_is_restated_once_a_window_and_the_state_line_every_beat`
holds the two cadences.

## Configuration — `SRC/config.ini`

Compiled into the binary; `APK_PLUGIN_CONFIG=<file>` overrides it.

| Key | Value | Read by |
|---|---|---|
| `enabled` | `true` | the runner's config publication |
| `topic` | `APK.audio/System/Protocols/dnssd` | the runner (`module_topic`) — where `config`/`status`/`host` go |
| `service_type`, `domain` | `_osc._udp`, `local.` | **nothing** — published only; the agent browses every type via the meta-query |
| `presence_protocols` | `dnssd` | `apk_plugin_runner::presence` |
| `presence_inactive_after_s` | `0` — departures only (mDNS goodbye or lapsed TTL) | `apk_plugin_runner::presence` |

Environment (from `plugin-base.yml`): `MQTT_HOST` (`APK_BAREMETAL_MQTT_HOST`,
default `127.0.0.1`), `MQTT_PORT` (default `1883`), `APK_MQTT_USERNAME`,
`APK_MQTT_PASSWORD`, `APK_NODE`, `APK_IMAGE_REV`.

## Console

`SRC/gui/manifest.json` declares the `dnssd` family (tab `11_DNS_SD`, tree
`7_Device_Consoles`); the panel template is `gui/dnssd/dnssd.json`. Each resolved service presents its own panel (PLAN-3413.01): `apk-dnssd.rs` names `panels = [dnssd]`, so apk-plugin-runner binds the template to every resolved service under `…/dnssd/Device/<service_type>/<instance>` and keeps it retained at `APK.audio/System/Gui/Panels/dnssd-<service_type>-<instance>`, emptied when `last_online` says offline or after `panels_expire_after_s` (480 s) of silence. The "Online since" field reads `online_since`.

## Build, run, test

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-dnssd
COMPOSE_PROFILES=discovery docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.DNSSD/Docker/docker-compose.yml' up -d --build
```

The self test (`src/self_test.rs`, module `dnssd`) checks that the self-test
topics build and `config.ini` names the module; at device depth only, it opens
and shuts down an mDNS daemon. Last checked 2026-10-30: `cargo test -p
apkaudio-dnssd` — 13 passed.

## Philosophy

What this code actually does, and where it does it.

* **Discovery is not kept; stopping is the retraction.** QoS 0, no retain, one
  `say`, a restate register instead of a dedupe filter — `src/lib.rs`, enforced
  by a test.
* **The bus is a shared cost.** The big picture restates every 120 s, the small
  liveness line every 30 s, and the log prints only what is news —
  `RESTATE`, `STATE_RESTATE`, `RestateClock`, `src/lib.rs`.
* **A device is a box, a service is one thing it offers.** Rows stay per
  service, presence is per host, and a host is gone only when its last service
  is — `run_browse_agent`, `src/lib.rs`.
* **Refusal over fabrication.** `model` comes only from a TXT key that states
  one, never the hostname; an unrecognised set of services stays `Network
  Host`; `vendor` stays blank for privacy addresses — `txt_model`,
  `dnssd_device_class`, `src/lib.rs`.
* **Identity is hardware, not an address.** The presence id moves to the MAC
  when one is readable and retires the hostname id — `src/lib.rs`.
* **Say whether you can see the network.** The agent publishes its own
  `listening` / `unavailable` state, because a config's presence cannot know
  whether the mDNS daemon came up — `publications_of`, `src/lib.rs`.
* **Structured over pretty.** A TXT record is published as a JSON object, not a
  `k=v | k=v` string — `txt_document`, `src/lib.rs`.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*

<!-- wiki:smoke -->
**Smoke test** — ✅ PASS 2/2 since 2026-10-30 12:51 EDT — [results](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md)
<!-- /wiki:smoke -->
