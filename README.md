# APK:plugin:DNSSD

DNS-SD continuous browse, one container.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `APK:plugins:Build` |
| **Source** | `APK:BareMetal/PLUGINS/PLUGIN:discovery:DNSSD` (bin `apk-dnssd`) (not copied here: the plugin image builds it where it is) |
| **Profile** | `discovery` |
| **Talks to** | the broker only |

Was a thread in `workers/discovery.rs`. Replaces the retired discovery:MDNS stub. Moved into its own container by PLAN-3316.01.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
