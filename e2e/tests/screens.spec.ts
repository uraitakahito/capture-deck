// 画面を、本物のブラウザで起こして見る。server は、サインインの設定なしで起きているので、画面は作り物のデータを出す
// （capture-ledger には、訊かない）。project（chromium・firefox・webkit）ごとに、同じ試験を流す。
import { expect, test, type Page } from '@playwright/test';
import { booted, collectProblems, expectState, frameMs, open, painted, renderer, started, state } from './helpers';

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
  const problems = await collectProblems(page);
  const measured: Record<string, number | null> = {};
  let drawer = '';
  for (const view of VIEWS) {
    await open(page, `/crawls?view=${view}`, 'crawls', view);
    // サインインの設定が無い server なので、作り物のデータ。
    await expectState(page, 'session', 'off');
    await expectState(page, 'data', 'sample');
    await expectState(page, 'crawls', /^[1-9][0-9]*$/);
    // 作り物のデータには、走っているクロールが在るので、どの見せ方でも、脈を打つ（動きを出している時）。
    await expectState(page, 'pulse', 'on');
    await booted(page);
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
  const problems = await collectProblems(page);
  const measured: Record<string, number | null> = {};
  for (const view of ['deck', 'space'] as const) {
    await open(page, `/crawls?view=${view}&sample=1500`, 'crawls', view);
    await expectState(page, 'pages', '1500');
    await booted(page);
    measured[view] = await frameMs(page);
    expect(measured[view], `${view}: 描きの時間が書かれない（描けていない）`).not.toBeNull();
  }
  const said = JSON.stringify({ project: info.project.name, pages: 1500, frameMs: measured });
  info.annotations.push({ type: 'measure', description: said });
  console.log(`measure: ${said}`);
  expect(problems).toEqual([]);
});

test('表の画面を、どれも開ける', async ({ page }) => {
  const problems = await collectProblems(page);
  for (const [path, screen] of SCREENS) {
    await open(page, `${path}?view=table`, screen, 'table');
    await painted(page);
  }
  expect(problems).toEqual([]);
});

test('キーが届く（空間のカメラを、矢印で回す）', async ({ page }) => {
  const problems = await collectProblems(page);
  // 動きを切って開く（自動の回りで、カメラが動かないように）。
  await open(page, '/crawls?view=space&motion=off', 'crawls', 'space');
  await expectState(page, 'motion', 'off');
  // 動きを切っている時は、脈を打たない。
  await expectState(page, 'pulse', 'off');
  await painted(page);
  const before = await state(page, 'camera');
  expect(before).not.toBeNull();
  await page.locator('#screen').focus();
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => state(page, 'camera')).not.toBe(before);
  expect(problems).toEqual([]);
});

test('答えの来ない頼みは、上限で切って、届かなかった時と同じに扱う', async ({ page }) => {
  // 起きた時に 1 度訊く /healthz に、答えを返さない。時計を進めて、読みの上限（60 秒。crates/core/src/patience.rs）を越す。
  await page.clock.install();
  await page.route('**/healthz', () => {
    // 答えない（頼みは、画面が切るまで、待ったまま）。
  });
  await page.goto('/crawls?view=table');
  await started(page);
  await expectState(page, 'session', 'checking');
  // 上限の手前では、まだ待っている。
  await page.clock.fastForward(55_000);
  await painted(page);
  expect(await state(page, 'session')).toBe('checking');
  // 上限を越えると、頼みを切り、サインインの様子は「分からない」に成る（届かなかった時と同じ）。
  await page.clock.fastForward(10_000);
  await expectState(page, 'session', 'unknown');
});

test('起動の演出は、開いた時に 1 度出て、終わる（boot=off では、出ない）', async ({ page }) => {
  const problems = await collectProblems(page);
  await open(page, '/crawls?view=deck', 'crawls', 'deck');
  // 出ている間か、もう終わった後（長さは 1.4 秒）。
  await expectState(page, 'boot', /^(running|done)$/);
  await expectState(page, 'boot', 'done');
  // 押すと、すぐ終わる。
  await page.reload();
  await started(page);
  // 上の帯の、切り替えの無い真ん中を押す: 演出は終わる。見せ方が替わらない事も見る（切り替えの上を押すと、演出が先に
  // 終わっていた時に、見せ方が替わってしまう。押しを下へ渡さない事は、crates/app の試験が、切り替えを名で引いて見る）。
  await page.locator('#screen').click({ position: { x: 640, y: 14 } });
  await expectState(page, 'boot', 'done');
  await painted(page);
  expect(await state(page, 'view')).toBe('deck');
  // URL で切ると、始めない。
  await open(page, '/crawls?view=deck&boot=off', 'crawls', 'deck');
  await painted(page);
  expect(await state(page, 'boot')).toBe('idle');
  expect(problems).toEqual([]);
});

test('音を入れて開いても、誤りを出さない（押した時に、鳴らせるようにする）', async ({ page }) => {
  const problems = await collectProblems(page);
  await open(page, '/crawls?view=space&sound=on&boot=off', 'crawls', 'space');
  await expectState(page, 'sound', 'on');
  // 押す・キーを打つ（音を鳴らす所を作り、動かすよう頼む）。鳴ったかは、ここでは見られない。
  await page.locator('#screen').click({ position: { x: 640, y: 700 } });
  await page.keyboard.press('ArrowLeft');
  await painted(page);
  // 初めは、鳴らさない。
  await open(page, '/crawls?view=space&boot=off', 'crawls', 'space');
  await expectState(page, 'sound', 'off');
  expect(problems).toEqual([]);
});

test('表のタブは、上の帯に並び、狭い窓では「その他」に入れ、右の端に重ならない', async ({ page }) => {
  const problems = await collectProblems(page);
  // 日本語の字の幅は、機械の font で替わりうるので、ちょうどの数は決めない（溢れる事・数の和・重ならない事を見る）。
  for (const width of [1280, 960]) {
    await page.setViewportSize({ width, height: 800 });
    await open(page, '/crawls?view=table&boot=off', 'crawls', 'table');
    await painted(page);
    const shown = Number(await state(page, 'tabs'));
    const more = Number(await state(page, 'tabs-more'));
    const gap = Number(await state(page, 'tabs-gap'));
    // 作り物のデータでは、タブは 8 つ（例外のタブも出る）。
    expect(shown + more, `${width}: 並べた数と「その他」の数の和`).toBe(8);
    expect(gap, `${width}: 最後のタブと右の端の組の間（負なら、重なっている）`).toBeGreaterThanOrEqual(0);
    if (width === 1280) {
      expect(more, '1280 では、みな並ぶ').toBe(0);
    } else {
      expect(more, '960 では、並べきれないタブが在る').toBeGreaterThanOrEqual(1);
    }
  }
  expect(problems).toEqual([]);
});

// 作り物のアーカイブのうち、「違いあり」の 1 つ（crates/core/src/sample.rs）。
const DIFFERS = '/archives/00000000-0000-4000-8000-000000000401';

/** 画面の写しの中の、違いの絵の塗りの色（赤紫 #ff00aa）に近い画素の数。 */
async function marked(page: Page): Promise<number> {
  const shot = (await page.screenshot()).toString('base64');
  return page.evaluate(async (base64) => {
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
    const canvas = document.createElement('canvas');
    [canvas.width, canvas.height] = [image.width, image.height];
    const pen = canvas.getContext('2d')!;
    pen.drawImage(image, 0, 0);
    const { data } = pen.getImageData(0, 0, image.width, image.height);
    let count = 0;
    for (let at = 0; at < data.length; at += 4) if (data[at] > 200 && data[at + 1] < 60 && data[at + 2] > 120 && data[at + 2] < 220) count += 1;
    return count;
  }, shot);
}

test('比べた絵 3 枚を、画面の中に描く', async ({ page }) => {
  const problems = await collectProblems(page);
  await open(page, `${DIFFERS}?view=table&boot=off`, 'archive', 'table');
  await expectState(page, 'replay', 'differs');
  await expectState(page, 'pictures', '3');
  await expectState(page, 'pictures-bad', '0');
  // 誤りは、写しを撮る前に見る: WebKit の時だけ、Playwright が、撮る前に、空の <style> を page に 1 度入れて（動きを
  // そろえるため）、それが CSP に断られる。画面の誤りではない。
  expect(problems).toEqual([]);
  // 違いの絵の、塗った所が、画面に出ている（絵は 1 枚の幅が 400 ほどなので、塗りは 1 万画素を越える）。
  await expect.poll(() => marked(page)).toBeGreaterThan(10_000);
});

test('壊れた絵だけを、開けないと言い、ほかの絵は出す', async ({ page }) => {
  const problems = await collectProblems(page);
  await page.route('**/sample/fidelity/replay.webp', async (route) => {
    // 途中で切れた絵（WebKit は、読めた所までだけを描いて、開けたと言う。画面が、開かせる前に見分ける）。
    const whole = await (await route.fetch()).body();
    await route.fulfill({ contentType: 'image/webp', body: whole.subarray(0, 400) });
  });
  await page.route('**/sample/fidelity/diff.webp', async (route) => {
    // 頭の印と長さは合っていて、中身の無い絵（ブラウザが、開けないと言う）。
    const whole = await (await route.fetch()).body();
    await route.fulfill({ contentType: 'image/webp', body: Buffer.from(whole).fill(0, 12) });
  });
  await open(page, `${DIFFERS}?view=table&boot=off`, 'archive', 'table');
  await expectState(page, 'pictures', '1');
  await expectState(page, 'pictures-bad', '2');
  expect(problems).toEqual([]);
});
