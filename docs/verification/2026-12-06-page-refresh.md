# Desktop and phone refresh verification, 6 December 2026

All 155 route and view cases passed in six Chromium configurations (930 checks). The fixture paired the production [web build](https://github.com/funforgiven/sroster/commit/4961a935dd59fa64624a5ee1bcbf7f6b6a7eab70), [API image](https://github.com/funforgiven/sroster/commit/ed95421dbf9b09c4259508e4ec53204de5ab7c8b) and [phBot publisher](https://github.com/funforgiven/sroster/commit/366def3a233c73e3394b4b6f5650275a141feaa7) with an isolated game session and a disposable SQLite database.

Each case received a fresh publisher update, then lost its WebSocket connection, encountered delayed or failed background reads and recovered. Across the matrix the runner injected 14,496 HTTP 503 responses. It checked for unexpected server failures, lost focus or selection, replaced controls, shifts over one CSS pixel in the heading or focused control, and horizontal overflow. The inventory case kept page three selected. The summary dialog and console filters retained an unsaved choice. [Browser runner](../../frontend/tests/browser/refresh-audit/README.md)

The two desktop layouts use 1,440 CSS pixels with the rail expanded or collapsed. The phone uses 390 CSS pixels. Each pair runs light and dark themes. The fixture exercises the populated, empty, signed-out and shared states shown below. The viewer cases cover the consent prompt and a synthetic active scene.

| Route | State | Expanded light | Expanded dark | Collapsed light | Collapsed dark | Phone light | Phone dark |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `/account` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/preferences?section=appearance` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/preferences?section=features` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=overview` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=statistics&tab=live` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=statistics&tab=dps` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=statistics&tab=history` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=statistics&tab=events` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=statistics&tab=drops` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=map` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=carried` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=equipment` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=avatar` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=job` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=job-pouch` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=pet` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=transport` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=storage` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=guild` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=inventory&tab=exchange` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=chat` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=training&tab=areas` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=training&tab=conditions` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=training&tab=collision` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=training&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=training&tab=script` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=training&tab=flowers` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=attack&tab=attack` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=attack&tab=buffs` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=attack&tab=party` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=attack&tab=party-options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=attack&tab=resurrect` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=attack&tab=healing` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=attack&tab=lure` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=potions` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=sockets` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=return-supplies` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=return-time` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=return-training` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=pet-return` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=berserk` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=monster-preferences` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=devil-spirit` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=scrolls` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=stat-points` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=protection&tab=misc` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=town&tab=buy` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=town&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=items` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=ez` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=store-attributes` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=sell-attributes` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=store-gold` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=dismantle` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pick-filter&tab=degrees` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=conditions&tab=rules` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=conditions&tab=builder` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=conditions&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=auto-configure` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=notifications&tab=events` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=notifications&tab=logs` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=notifications&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=party&tab=party` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=party&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=party&tab=matching` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=party&tab=taxi` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=party&tab=taxi-options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=party&tab=forgotten-world` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=union-party` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=players` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=guild` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=academy&tab=academy` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=academy&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=academy&tab=matching` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=guild-storage` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=sharing` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=stall&tab=stall` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=stall&tab=inventory` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=stall&tab=filter` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=stall&tab=consignment` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=stall&tab=sales` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=stall&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=trade&tab=loop` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=trade&tab=items` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=trade&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=gear` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=attribute` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=alchemic` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=dismantle` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=disjoint` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=upgrade` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=job-blues` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=alchemy&tab=history` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=masteries&tab=tree` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=masteries&tab=learned` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=masteries&tab=catalog` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=quest&tab=active` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=quest&tab=all` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=quest&tab=options` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pet&tab=attack` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pet&tab=transport` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pet&tab=pickup` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pet&tab=fellow` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=pet&tab=unknown` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1/3d` | first open | Pass | Pass | Pass | Pass | Pass | Pass |
| `/installations` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/sharing` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/alerts` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/notifications` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/notes` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/map` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/schedules` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/history?view=events` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/history?view=drops` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/history?view=levels` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/history?view=deaths` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/history?view=guild-storage` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/history?view=gold` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/history?view=summary` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/market` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/layouts` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/layouts/00000000-0000-4000-a000-000000000001` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/items` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/feedback/review` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/feedback/review/00000000-0000-4000-a000-000000000002` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/overlay` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/stream` | missing link | Pass | Pass | Pass | Pass | Pass | Pass |
| `/shared` | missing link | Pass | Pass | Pass | Pass | Pass | Pass |
| `/shared` | valid shared link | Pass | Pass | Pass | Pass | Pass | Pass |
| `/stream` | valid shared link | Pass | Pass | Pass | Pass | Pass | Pass |
| `/no-such-fixture-route` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/items` | On character | Pass | Pass | Pass | Pass | Pass | Pass |
| `/items` | Storage | Pass | Pass | Pass | Pass | Pass | Pass |
| `/items` | Guild | Pass | Pass | Pass | Pass | Pass | Pass |
| `/items` | Stall | Pass | Pass | Pass | Pass | Pass | Pass |
| `/market` | Weapons | Pass | Pass | Pass | Pass | Pass | Pass |
| `/market` | Armor | Pass | Pass | Pass | Pass | Pass | Pass |
| `/market` | Shields | Pass | Pass | Pass | Pass | Pass | Pass |
| `/market` | Accessories | Pass | Pass | Pass | Pass | Pass | Pass |
| `/market` | Other | Pass | Pass | Pass | Pass | Pass | Pass |
| `/notes` | All | Pass | Pass | Pass | Pass | Pass | Pass |
| `/notes` | Done | Pass | Pass | Pass | Pass | Pass | Pass |
| `/layouts?surface=roster&device=phone&sort=newest` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/layouts?surface=roster&device=computer&sort=used` | Default | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1/3d` | active scene | Pass | Pass | Pass | Pass | Pass | Pass |
| `/` | summary settings draft | Pass | Pass | Pass | Pass | Pass | Pass |
| `/characters/1?panel=overview` | console settings draft | Pass | Pass | Pass | Pass | Pass | Pass |
| `/` | signed out | Pass | Pass | Pass | Pass | Pass | Pass |
| `/market` | signed out | Pass | Pass | Pass | Pass | Pass | Pass |
| `/layouts` | signed out | Pass | Pass | Pass | Pass | Pass | Pass |
| `/layouts/00000000-0000-4000-a000-000000000001` | signed out | Pass | Pass | Pass | Pass | Pass | Pass |
| `/shared` | valid shared link, signed out | Pass | Pass | Pass | Pass | Pass | Pass |
| `/stream` | valid shared link, signed out | Pass | Pass | Pass | Pass | Pass | Pass |
