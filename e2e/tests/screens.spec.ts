// 画面を、本物のブラウザで起こして見る。server は、サインインの設定なしで起きているので、画面は作り物のデータを出す
// （capture-ledger には、訊かない）。project（chromium・firefox・webkit）ごとに、同じ試験を流す。
import { expect, test } from '@playwright/test';
import { collectProblems, expectState, frameMs, open, painted, renderer, state } from './helpers';

const VIEWS = ['table', 'deck', 'space'] as const;

// 表の画面の、入口の path と、画面の名（<body> の data-screen）。
const SCREENS: [string, string][] = [
  ['/', 'crawls'],
  ['/crawls', 'crawls'],
  ['/start', 'start'],
  ['/archives', 'archives'],
  ['/search', 'search'],
  ['/exemptions', 'exemptions'],
  ['/schedules', 'schedules'],
  ['/changes', 'changes'],
  ['/capture-scripts', 'scripts'],
];

test('起きて、3 つの見せ方を描き、描きの時間を言う', async ({ page }, info) => {
  const problems = collectProblems(page);
  const measured: Record<string, number | null> = {};
  let drawer = '';
  for (const view of VIEWS) {
    await open(page, `/crawls?view=${view}`, 'crawls', view);
    // サインインの設定が無い server なので、作り物のデータ。
    await expectState(page, 'session', 'off');
    await expectState(page, 'data', 'sample');
    await expectState(page, 'crawls', /^[1-9][0-9]*$/);
    measured[view] = await frameMs(page);
    expect(measured[view], `${view}: 描きの時間が書かれない（描けていない）`).not.toBeNull();
    drawer = await renderer(page);
  }
  // 量った数は、試験の記録に残す（通る・落ちるは、決めない。ブラウザと、GPU の在る無しで、大きく違う）。
  const said = JSON.stringify({ project: info.project.name, renderer: drawer, frameMs: measured });
  info.annotations.push({ type: 'measure', description: said });
  console.log(`measure: ${said}`);
  expect(problems).toEqual([]);
});

test('ページが多い時（作り物の 1,500 枚）も描き、描きの時間を言う', async ({ page }, info) => {
  const problems = collectProblems(page);
  const measured: Record<string, number | null> = {};
  for (const view of ['deck', 'space'] as const) {
    await open(page, `/crawls?view=${view}&sample=1500`, 'crawls', view);
    await expectState(page, 'pages', '1500');
    measured[view] = await frameMs(page);
    expect(measured[view], `${view}: 描きの時間が書かれない（描けていない）`).not.toBeNull();
  }
  const said = JSON.stringify({ project: info.project.name, pages: 1500, frameMs: measured });
  info.annotations.push({ type: 'measure', description: said });
  console.log(`measure: ${said}`);
  expect(problems).toEqual([]);
});

test('表の画面を、どれも開ける', async ({ page }) => {
  const problems = collectProblems(page);
  for (const [path, screen] of SCREENS) {
    await open(page, `${path}?view=table`, screen, 'table');
    await painted(page);
  }
  expect(problems).toEqual([]);
});

test('キーが届く（空間のカメラを、矢印で回す）', async ({ page }) => {
  const problems = collectProblems(page);
  // 動きを切って開く（自動の回りで、カメラが動かないように）。
  await open(page, '/crawls?view=space&motion=off', 'crawls', 'space');
  await expectState(page, 'motion', 'off');
  await painted(page);
  const before = await state(page, 'camera');
  expect(before).not.toBeNull();
  await page.locator('#screen').focus();
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => state(page, 'camera')).not.toBe(before);
  expect(problems).toEqual([]);
});
