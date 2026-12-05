# Pickup counters and customization refresh checks, 6 December 2026

Ran the [release frontend](https://github.com/funforgiven/sroster/commit/f72edfc) with the [production API image](https://github.com/funforgiven/sroster/commit/9b4180c) and the existing Gorgonzola [publisher](https://github.com/funforgiven/sroster/commit/366def3) against an isolated fixture. Every route and view received a changing report, a WebSocket interruption, failed HTTP reads and recovery. The matrix covered the same [155 route and view combinations](2026-12-06-page-refresh.md) including the selected inventory page and the open customization controls. [Reproduction instructions](../../frontend/tests/browser/refresh-audit/README.md)

| Chromium layout | Cases passed | Injected HTTP 503 responses |
| --- | ---: | ---: |
| Expanded desktop, light | 155 | 2,458 |
| Expanded desktop, dark | 155 | 2,458 |
| Collapsed desktop, light | 155 | 2,458 |
| Collapsed desktop, dark | 155 | 2,458 |
| Phone, light | 155 | 2,332 |
| Phone, dark | 155 | 2,332 |
| **Total** | **930** | **14,496** |

The dedicated three-session case exercised a desktop owner, the same owner on a phone, and a read-only friend on a separate phone. It verified the initial rare/current-run choice, exclusion of a pre-run pickup, both native filter flag sources, manual selections, mode and period changes, and independent Console filters. [Session assertions](../../frontend/tests/browser/refresh-audit/preferences.html)
