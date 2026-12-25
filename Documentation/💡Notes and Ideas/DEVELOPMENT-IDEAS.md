# Development ideas in PLUGIN.DNSSD

← [Notes and Ideas](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

These are directions that the code and its history show. This page holds no to-do list. Roadmap items live only in the monorepo `roadmap.htm`.

## Adapter, domain, topics, agent

The split keeps `mdns_sd` in one file and makes every decision testable with no daemon and no broker.

## A catch-all listener

The plugin sees services that no vendor plugin knows. It names a device class and, when it can, a MAC vendor.

## One record instead of many leaves

The crate header says that the Device Registry work of Phase 4 replaces the field-per-topic shape with one `DeviceRecord` document (`src/lib.rs`, contracts D1).

*Part of APK.audio. MIT Licence.*
