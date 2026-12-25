# PLUGIN.DNSSD operator manual

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

This manual is in ASD-STE100 Simplified Technical English.

## Purpose

This plugin lists every service that devices on your network advertise with DNS-SD (Bonjour, Zeroconf). It does not send anything to a device except mDNS questions. You cannot control a device with it.

## Before you start

- The broker must run on the node.
- The node and the devices must be on the same network segment.
- The node must have the `discovery` role, or you must use the `discovery` profile.

## Start the plugin

1. Open a terminal in the APK.audio monorepo.
2. Start the container:

```sh
COMPOSE_PROFILES=discovery docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.DNSSD/Docker/docker-compose.yml' up -d
```

3. Watch `APK.audio/System/Protocols/dnssd/Device/#`.
4. Wait up to 120 seconds for the full list.

## Screen description

Each service presents one panel. The panel shows fields only. It has no controls.

![Shipped DNS-SD panel template](../%F0%9F%93%B8Shots/panel-service.png)

The picture shows the shipped template with no device. The Touch Panel Builder draws it.

## Operate

1. Read the service type and the instance name from the topic.
2. Read `addresses`, `port` and `txt` to reach the service.
3. Read `mac` and `vendor` to know the maker. They stay empty for private IPv6 addresses.
4. Read `APK.audio/Discovery/dnssd/#` for one presence document for each host.

## Troubleshooting

| Problem | Cause | Action |
|---|---|---|
| The tree is empty | The agent is down, or the network blocks mDNS | Check the container, then the network |
| A device shows late | The list is restated every 120 seconds | Wait |
| `vendor` is empty | The host uses a privacy address | No action; the MAC is not in the address |
| The panel goes away | The service said nothing for 480 seconds | Check the device |
| The container restarts again and again | The mDNS daemon or the meta-browse was refused | Read the log, then check port 5353 |

## Limits

- The device messages are not retained. A new subscriber waits for the next restate.
- `status` of a plugin is `discovery-only`. The plugin cannot write to a device.

*Part of APK.audio. MIT Licence.*
