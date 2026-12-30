// 試験の道具。
//
// 画面は 1 枚の canvas に描くので、字やボタンを DOM から拾えない。見るのは、画面が <body> の data- に書く様子（どの画面か・
// どの見せ方か・カメラの向き・1 回の描きの時間）と、console。
import { expect, type Page } from '@playwright/test';

/** console の誤り・script の例外・CSP の違反を集める（ページを開く前に呼ぶ）。 */
export async function collectProblems(page: Page): Promise<string[]> {
  const problems: string[] = [];
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(`console: ${message.text()}`);
  });
  page.on('pageerror', (error) => problems.push(`pageerror: ${error.message}`));
  await page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (e) => console.error(`csp: ${e.violatedDirective} ${e.blockedURI}`));
  });
  return problems;
}

/** 画面の様子の欄（<body> の data-）が、その値になるまで待つ。 */
export const expectState = (page: Page, name: string, value: string | RegExp) => expect(page.locator('body')).toHaveAttribute(`data-${name}`, value);

/** 画面の様子の欄を読む（無ければ null）。 */
export const state = (page: Page, name: string) => page.locator('body').getAttribute(`data-${name}`);

/** 画面が起きるまで待つ。起こせなかった時は、画面が出した訳（#message の字）を添えて落とす。 */
export async function started(page: Page): Promise<void> {
  await expectState(page, 'state', /^(started|error)$/);
  const said = await page.locator('#message').textContent();
  expect(await state(page, 'state'), `画面を起こせない: ${said}`).toBe('started');
}

/** 開いて、画面が起き、その画面と見せ方に成るまで待つ。 */
export async function open(page: Page, url: string, screen: string, view: string): Promise<void> {
  await page.goto(url);
  await started(page);
  await expectState(page, 'screen', screen);
  await expectState(page, 'view', view);
}

/** 起動の演出が終わるまで待つ（描きの時間を量る前に。演出の間の描きを、量った数に混ぜない）。 */
export const booted = (page: Page) => expectState(page, 'boot', /^(done|idle)$/);

/** 画面が 2 枚描くまで待つ（受けたキーが、次の 1 枚に効いた後）。 */
export async function painted(page: Page): Promise<void> {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
}

/**
 * 1 回の描きにかかった時間の平均（ミリ秒。画面が、決まった回数ごとに <body> の data-frame-ms に書く）を、新しく量る。
 * 画面は、変わった時だけ描くので、量る間、pointer を動かして、描かせ続ける。`seconds` の内に書かれなければ null。
 */
export async function frameMs(page: Page, seconds = 15): Promise<number | null> {
  const until = Date.now() + seconds * 1000;
  let step = 0;
  /** 欄を消して、次に書かれる数を待つ。 */
  const next = async (): Promise<number | null> => {
    await page.evaluate(() => delete document.body.dataset.frameMs);
    for (; Date.now() < until; step += 1) {
      await page.mouse.move(200 + (step % 40) * 20, 300 + (step % 7) * 30);
      await painted(page);
      const said = await state(page, 'frame-ms');
      if (said !== null) return Number(said);
    }
    return null;
  };
  // 画面は、決まった回数の描きを溜めて、平均を書く。欄を消した後の初めの数は、消す前の描き（起きた直後の重い描き）を
  // 含みうるので、捨てて、その次の数を使う。
  if ((await next()) === null) return null;
  return next();
}

/** 画面の canvas が、どの道で描いているか（WebGPU か WebGL2）と、WebGL2 なら、描き手の名。 */
export async function renderer(page: Page): Promise<string> {
  return page.evaluate(() => {
    const canvas = document.getElementById('screen') as HTMLCanvasElement;
    // もう別の種類の context を持つ canvas は、null を返す（新しく作らない）。
    const gl = canvas.getContext('webgl2');
    if (!gl) return canvas.getContext('webgpu') ? 'webgpu' : 'unknown';
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    return `webgl2 (${info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER)})`;
  });
}
