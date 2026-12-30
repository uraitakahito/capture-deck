// 画面のブラウザの試験の設定。同じ commit の capture-deck-server を、サインインの設定なし（作り物のデータ）で、自分で取った
// port（127.0.0.1:0）に起こして、3 つの engine（Chromium・Firefox・WebKit）で開く。capture-ledger も、ほかの上流も、要らない。
//   DECK_E2E_SERVER  起こす capture-deck-server の binary（既定は ../target/debug/capture-deck-server）。画面（wasm）を
//                    埋め込んだ物でなければならない（ci/build-web.sh の後に build する）
// 見るのは、ブラウザごとに違いうる所だけ: 起きる・描ける・キーが届く・console に誤りが無い・1 回の描きの時間。
// 何がどう描かれるかは、crates/app の試験（egui_kittest）が見る。
import { defineConfig } from '@playwright/test';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// 既定の場所は、この file の場所から解く（どの folder から流しても、同じ binary を指す）。
const server = process.env.DECK_E2E_SERVER
  ? resolve(process.env.DECK_E2E_SERVER)
  : fileURLToPath(new URL('../target/debug/capture-deck-server', import.meta.url));

export default defineConfig({
  testDir: 'tests',
  // 1 つの server を、順に開く（描きの時間を量るので、並べない）。
  fullyParallel: false,
  workers: 1,
  // やり直さない（時々落ちる試験を隠さない）。
  retries: 0,
  forbidOnly: !!process.env.CI,
  // 試験 1 本の上限。量る試験は、見せ方ごとに、起きるのを待ち（下の 20 秒まで）、描きの時間を待つ（15 秒まで）ので、
  // 既定の 30 秒では、遅い runner で、訳の分かる失敗の前に切れる。
  timeout: 150_000,
  // 画面（wasm が 7 MB ほど）を読んで起きるまでに、CI の runner では数秒かかる（既定は 5 秒）。
  expect: { timeout: 20_000 },
  outputDir: 'test-results',
  reporter: process.env.CI ? [['list'], ['html', { open: 'never', outputFolder: 'playwright-report' }]] : 'list',
  use: {
    // main の process で読む時は、まだ port が無い（使うのは、port を受けた後に起きる worker）。
    baseURL: `http://127.0.0.1:${process.env.E2E_DECK_PORT}`,
    viewport: { width: 1280, height: 800 },
    timezoneId: 'Asia/Tokyo',
    locale: 'ja-JP',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    {
      name: 'chromium',
      // 画面は WebGPU か WebGL2 で描く。GPU の無い runner でも描けるよう、WebGL をソフト（SwiftShader）で描かせる。
      use: { browserName: 'chromium', launchOptions: { args: ['--enable-unsafe-swiftshader', '--use-angle=swiftshader', '--ignore-gpu-blocklist'] } },
    },
    {
      name: 'firefox',
      // GPU の無い所（CI の runner）の Firefox は、WebGL2 を作れない（画面は、WebGL2 が無いと起きない）: 設定で強いて
      // 使わせても、画面の無い（headless の）形では、作れなかった。だから、CI では、仮の画面（Xvfb）の上で、画面の在る形で
      // 起こし（DECK_E2E_FIREFOX_HEADED=1）、WebGL をソフトで描かせる。本物の Firefox の既定とは違うので、GPU の無い
      // 機械で起きるかは、ここでは分からない。
      use: {
        browserName: 'firefox',
        headless: process.env.DECK_E2E_FIREFOX_HEADED ? false : undefined,
        launchOptions: { firefoxUserPrefs: { 'webgl.force-enabled': true } },
      },
    },
    { name: 'webkit', use: { browserName: 'webkit' } },
  ],
  webServer: {
    // サインインの設定（DECK_OIDC_*）が無ければ、server は capture-ledger に訊かず、画面は作り物のデータを出す。
    // 試験を流す人の環境に、server の設定が在っても、渡さない（上流の場所も。形の違う値が在ると、server が起きない）。
    command: `exec env -u DECK_OIDC_ISSUER -u DECK_OIDC_CLIENT_ID -u DECK_SESSION_FILE -u DECK_LEDGER_URL -u DECK_VALIDATOR_URL "${server}"`,
    env: { DECK_LISTEN: '127.0.0.1:0' },
    // port は、server が自分で取り、起きた行（listen=127.0.0.1:<port>）で知らせる。wait が、その行から port を読み、
    // 環境変数 E2E_DECK_PORT に置く（試験を流す worker が読む）。port の後に、空白か行の終わりが要る。
    wait: { stdout: / listen=127\.0\.0\.1:(?<e2e_deck_port>[1-9][0-9]*)\s/ },
    timeout: 60_000,
    reuseExistingServer: false,
  },
});
