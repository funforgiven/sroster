import {readFile} from 'node:fs/promises';
import {pathToFileURL} from 'node:url';

export async function casesFor(frontend) {
  const registry = name => import(pathToFileURL(frontend + '/src/lib/' + name + '.ts').href);
  const {characterPanels} = await registry('character-panels');
  const {characterTabs} = await registry('character-tabs');
  const source = await readFile(frontend + '/src/app.tsx', 'utf8');
  const routes = [...source.matchAll(/^\s+path: "([^"]+)"/gm)].map(match => match[1]);
  if (!routes.includes('/characters/$id')) throw Error('Router path discovery failed');
  const cases = [];
  for (const route of routes) {
    if (route === '/characters/$id') {
      for (const panel of Object.keys(characterPanels)) {
        for (const tab of Object.keys(characterTabs[panel] ?? {default: null})) {
          cases.push({path: '/characters/1?panel=' + panel + (tab === 'default' ? '' : '&tab=' + tab)});
        }
      }
    } else if (route === '/history') {
      for (const view of ['events','drops','levels','deaths','guild-storage','gold','summary'])
        cases.push({path: '/history?view=' + view});
    } else if (route === '/preferences') {
      for (const section of ['appearance','features']) cases.push({path: '/preferences?section=' + section});
    } else {
      const path = route.replace('/characters/$id', '/characters/1')
        .replace('/layouts/$id', '/layouts/00000000-0000-4000-a000-000000000001')
        .replace('/feedback/review/$id', '/feedback/review/00000000-0000-4000-a000-000000000002');
      if (path.includes('$')) throw Error('Provide a fixture for ' + path);
      cases.push({path});
    }
  }
  cases.push({path:'/shared#' + 'b'.repeat(43)}, {path:'/stream#' + 'c'.repeat(43)}, {path:'/no-such-fixture-route'});
  for (const [path, count] of [['/items',5],['/market',6],['/notes',3]]) {
    for (let choice = 1; choice < count; choice++) cases.push({path, choice});
  }
  for (const path of ['/layouts?surface=roster&device=phone&sort=newest',
    '/layouts?surface=roster&device=computer&sort=used']) cases.push({path});
  cases.push({path:'/characters/1/3d', openViewer:true});
  for (const path of ['/', '/market', '/layouts', '/layouts/00000000-0000-4000-a000-000000000001',
    '/shared#' + 'b'.repeat(43), '/stream#' + 'c'.repeat(43)]) cases.push({path,guest:true});
  return cases;
}
