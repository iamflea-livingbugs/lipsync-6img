// 把项目根目录的 LipsyncV3.html 拷成 Tauri 的前端入口 src/index.html。
// 只维护 LipsyncV3.html 一份代码，打包前跑一次这个脚本。
//
// 用法（在 app 目录下）：
//   node sync.mjs
//   npx tauri build
import { readFileSync, writeFileSync, mkdirSync, existsSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

// 项目结构：
//   LipsyncV3/
//     LipsyncV3.html     <- 唯一真源，浏览器双击也能用
//     app/               <- Tauri 工程（当前目录）
//       sync.mjs
//       src/index.html   <- 由本脚本生成，不要手改
const candidates = [
  resolve(here, "../LipsyncV3.html"), // 项目根（正常情况）
  resolve(here, "LipsyncV3.html"),    // 备用
];

const src = candidates.find((p) => existsSync(p));
if (!src) {
  console.error(
    "找不到 LipsyncV3.html。请确认它在 " + resolve(here, "..") + " 下。"
  );
  process.exit(1);
}

const dst = resolve(here, "src/index.html");
const buf = readFileSync(src);
mkdirSync(dirname(dst), { recursive: true });
writeFileSync(dst, buf);

console.log(
  `已同步 ${src} -> src/index.html (${(buf.length / 1024).toFixed(1)} KB)`
);
