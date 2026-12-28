// Draws the PNG icons of the app from `icon.svg`: run `npm run icons` after changing it.
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "@playwright/test";

const web = join(import.meta.dirname, "..");
const drawing = readFileSync(join(web, "icon.svg"), "utf8");

// Android may cut a maskable icon to a circle: the letter is drawn a little smaller to stay
// inside it, while the board and the ribbon still reach the edge.
const icons = [
  { name: "icon-192", size: 192, scale: 1 },
  { name: "icon-512", size: 512, scale: 1 },
  { name: "maskable-512", size: 512, scale: 0.92 },
  { name: "apple-180", size: 180, scale: 1 },
];

mkdirSync(join(web, "public", "icons"), { recursive: true });
const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH });
const page = await browser.newPage();
for (const { name, size, scale } of icons) {
  await page.setViewportSize({ width: size, height: size });
  await page.setContent(`<style>body { margin: 0 } svg { display: block }</style>${drawing}`);
  await page.locator("svg").evaluate(
    (svg, { size, scale }) => {
      svg.setAttribute("width", String(size));
      svg.setAttribute("height", String(size));
      // Everything but the board, around the centre of the 512 by 512 drawing.
      const group = document.createElementNS("http://www.w3.org/2000/svg", "g");
      const rest = 256 * (1 - scale);
      group.setAttribute("transform", `translate(${rest} ${rest}) scale(${scale})`);
      group.append(...svg.querySelectorAll(":scope > path"));
      svg.append(group);
    },
    { size, scale },
  );
  await page.screenshot({ path: join(web, "public", "icons", `${name}.png`) });
}
await browser.close();
