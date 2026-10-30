# Smoke test — PLUGIN.DNSSD

Is `PLUGIN.DNSSD` deployed? Written by `.apk.scripts/smoke.py` from the module's own shape; what each check means is in that script's header.

← [Wiki home](../README.md)

**✅ PASS** — 2/2 checks, since 2026-10-30 12:51 EDT

| Check | Target | Result | Detail |
|---|---|---|---|
| pushed | [APK.plugin.discovery.DNSSD](https://github.com/LikeDotAudio/APK.plugin.discovery.DNSSD.git) | ✅ | HEAD is on origin |
| container | `Plugin-DNSSD` | ✅ | running, healthy |

Re-run: `python3 .apk.scripts/smoke.py PODS/POD.THICK/PLUGINS/PLUGIN.DNSSD`

<!-- smoke:sig 41324901d7b2 since 2026-10-30 12:51 EDT -->
