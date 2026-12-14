import DOMPurify from "dompurify";
import { marked } from "marked";

/** Image hosts that are Modrinth's own (shown even with other websites' images turned off). */
const MODRINTH_IMAGE_HOSTS = ["cdn.modrinth.com", "cdn-raw.modrinth.com"];

// Set for the duration of one renderMarkdown call (DOMPurify hooks are global).
let blockExternalImages = false;
let blockedImages = 0;

// Images in descriptions load only when scrolled near, and never send a referrer. With other
// websites' images turned off (Settings → Privacy), those lose their address so they never load.
DOMPurify.addHook("afterSanitizeAttributes", (node) => {
  if (node.tagName !== "IMG") return;
  node.setAttribute("loading", "lazy");
  node.setAttribute("referrerpolicy", "no-referrer");
  if (!blockExternalImages) return;
  let host = "";
  try {
    host = new URL(node.getAttribute("src") ?? "").hostname;
  } catch {
    // No usable address: it wouldn't load anyway.
  }
  if (!MODRINTH_IMAGE_HOSTS.includes(host)) {
    node.removeAttribute("src");
    node.removeAttribute("srcset");
    node.setAttribute("data-blocked", "");
    blockedImages += 1;
  }
});

/**
 * Turns a project's Markdown (which may include HTML) into safe HTML. Descriptions come from
 * strangers, and Wisp's window can talk to the launcher, so anything that could run code, load
 * a frame, submit a form or restyle the page is stripped.
 */
export function renderMarkdown(source: string, { externalImages = true } = {}): { html: string; blockedImages: number } {
  const html = marked.parse(source, { async: false, gfm: true, breaks: false });
  blockExternalImages = !externalImages;
  blockedImages = 0;
  try {
    const clean = DOMPurify.sanitize(html, {
      USE_PROFILES: { html: true },
      FORBID_TAGS: ["style", "iframe", "frame", "object", "embed", "form", "input", "button", "textarea", "select", "video", "audio"],
      FORBID_ATTR: ["style", "class", "id"],
      // The address check above also runs on plain attributes, which would strip centring, picture
      // sizes and table spans. These only ever hold a direction or a number, never an address.
      ADD_URI_SAFE_ATTR: ["align", "valign", "width", "height", "colspan", "rowspan", "start", "dir", "lang"],
      ALLOWED_URI_REGEXP: /^(?:https?:|#)/i,
      RETURN_DOM_FRAGMENT: true,
    });
    dress(clean);
    const box = document.createElement("div");
    box.append(clean);
    return { html: box.innerHTML, blockedImages };
  } finally {
    blockExternalImages = false;
  }
}

// ── Dressing: marks the shapes descriptions use (FAQs, badge rows, callouts, tables) with
// data-wisp attributes, so .prose-wisp can style them in every look. Runs after sanitising, and only
// adds Wisp's own attributes and wrappers: nothing from the description itself gains any power. ──

const QA_MARK = /^\s*(Q|A)\s*[:.)\-–]?\s*$/i;
const QA_PREFIX = /^\s*(Q|A)\s*[:.)\-–]\s*/i;
const CALLOUT = /^\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*/i;
const CALLOUT_TITLES: Record<string, string> = { note: "Note", tip: "Tip", important: "Important", warning: "Warning", caution: "Caution" };

const isBlank = (node: Node) => node.nodeType === Node.TEXT_NODE && !(node.textContent ?? "").replace(/\u00a0/g, " ").trim();
const isElement = (node: Node | null): node is HTMLElement => node?.nodeType === Node.ELEMENT_NODE;

/** The first child that isn't blank text. */
function firstContent(el: Element): Node | null {
  for (const node of el.childNodes) if (!isBlank(node)) return node;
  return null;
}

/** "Q" or "A" when a paragraph opens with a question or answer mark (**Q**:, **Q:**, Q:), taking the mark out. */
function takeQaMark(p: HTMLElement): "q" | "a" | null {
  const first = firstContent(p);
  if (isElement(first) && /^(STRONG|B)$/.test(first.tagName)) {
    const text = first.textContent ?? "";
    const whole = QA_MARK.exec(text);
    if (whole) {
      // **Q**: question. The mark is the whole bold run; the colon follows it as text.
      const next = first.nextSibling;
      if (next?.nodeType === Node.TEXT_NODE) next.textContent = (next.textContent ?? "").replace(/^\s*[:.)\-–]?\s*/, "");
      first.remove();
      return whole[1].toLowerCase() as "q" | "a";
    }
    const lead = QA_PREFIX.exec(text);
    const inner = first.firstChild;
    if (lead && inner?.nodeType === Node.TEXT_NODE && QA_PREFIX.test(inner.textContent ?? "")) {
      // **Q: the whole question in bold**
      inner.textContent = (inner.textContent ?? "").replace(QA_PREFIX, "");
      return lead[1].toLowerCase() as "q" | "a";
    }
    return null;
  }
  if (first?.nodeType === Node.TEXT_NODE) {
    const lead = QA_PREFIX.exec(first.textContent ?? "");
    if (lead) {
      first.textContent = (first.textContent ?? "").replace(QA_PREFIX, "");
      return lead[1].toLowerCase() as "q" | "a";
    }
  }
  return null;
}

/** Turns a marked paragraph into a tag and its text, side by side. */
function dressQa(p: HTMLElement, kind: "q" | "a") {
  const text = document.createElement("span");
  text.setAttribute("data-wisp", "qa-text");
  text.append(...p.childNodes);
  const tag = document.createElement("span");
  tag.setAttribute("data-wisp", "qa-tag");
  tag.setAttribute("aria-hidden", "true");
  tag.textContent = kind.toUpperCase();
  p.setAttribute("data-wisp", kind);
  p.append(tag, text);
}

/** True when an element holds only pictures (each maybe in a link), with nothing to read between them. */
function pictureCount(el: Element): number {
  let count = 0;
  for (const node of el.childNodes) {
    if (isBlank(node)) continue;
    if (!isElement(node)) return 0;
    if (node.tagName === "BR" || node.getAttribute("data-wisp") === "spacer") continue;
    if (node.tagName === "IMG") {
      count += 1;
      continue;
    }
    if (node.tagName === "A") {
      const kids = [...node.childNodes].filter((kid) => !isBlank(kid));
      if (kids.length === 1 && isElement(kids[0]) && kids[0].tagName === "IMG") {
        count += 1;
        continue;
      }
    }
    return 0;
  }
  return count;
}

function dress(root: DocumentFragment) {
  // Empty spacer paragraphs (<p>&nbsp;</p>): the styles already give headings their room.
  for (const p of root.querySelectorAll("p")) {
    if (!(p.textContent ?? "").replace(/\u00a0/g, " ").trim() && !p.querySelector("img")) p.setAttribute("data-wisp", "spacer");
  }

  // Rows of badges and buttons, and pictures standing alone.
  for (const el of root.querySelectorAll("p, center, div")) {
    if (el.hasAttribute("data-wisp")) continue;
    const count = pictureCount(el);
    if (count >= 2) el.setAttribute("data-wisp", "badges");
    else if (count === 1) el.setAttribute("data-wisp", "figure");
  }

  // A small picture inside a sentence's link (a host's logo before its offer): an inline icon.
  for (const link of root.querySelectorAll("a")) {
    const words = (link.textContent ?? "").trim();
    if (words && link.querySelector("img")) link.setAttribute("data-wisp", "icon-link");
  }

  // GitHub-style callouts: > [!NOTE] ...
  for (const quote of root.querySelectorAll("blockquote")) {
    const first = quote.querySelector(":scope > p");
    const lead = first?.firstChild;
    const match = lead?.nodeType === Node.TEXT_NODE ? CALLOUT.exec(lead.textContent ?? "") : null;
    if (!first || !lead || !match) continue;
    const kind = match[1].toLowerCase();
    lead.textContent = (lead.textContent ?? "").replace(CALLOUT, "");
    if (first.firstChild?.nodeName === "BR") first.firstChild.remove();
    if (!(first.textContent ?? "").trim() && !first.querySelector("img")) first.remove();
    const title = document.createElement("p");
    title.setAttribute("data-wisp", "callout-title");
    title.textContent = CALLOUT_TITLES[kind];
    quote.prepend(title);
    quote.setAttribute("data-wisp", "callout");
    quote.setAttribute("data-kind", kind);
  }

  // FAQs: paragraphs opening with Q: and A:. In a quote, the quote becomes the card; loose on the
  // page, each question and what follows it (up to the next question or heading) is gathered into one.
  const marked: HTMLElement[] = [];
  for (const p of root.querySelectorAll("p")) {
    if (p.hasAttribute("data-wisp")) continue;
    const kind = takeQaMark(p);
    if (!kind) continue;
    dressQa(p, kind);
    marked.push(p);
  }
  for (const p of marked) {
    if (p.getAttribute("data-wisp") !== "q") continue;
    const parent = p.parentElement;
    if (parent?.tagName === "BLOCKQUOTE") {
      if (!parent.hasAttribute("data-wisp")) parent.setAttribute("data-wisp", "faq");
      continue;
    }
    const card = document.createElement("div");
    card.setAttribute("data-wisp", "faq");
    p.before(card);
    let node: ChildNode | null = p;
    let answered = false;
    while (node) {
      const next: ChildNode | null = node.nextSibling;
      if (node !== p && isElement(node)) {
        const role = node.getAttribute("data-wisp");
        if (role === "q" || /^(H[1-6]|HR|BLOCKQUOTE|DETAILS|TABLE)$/.test(node.tagName)) break;
        if (role === "a") answered = true;
        else if (!answered) break;
      }
      card.append(node);
      node = next;
    }
  }

  // Wide tables scroll inside their own frame rather than the page.
  for (const table of root.querySelectorAll("table")) {
    const frame = document.createElement("div");
    frame.setAttribute("data-wisp", "table");
    table.before(frame);
    frame.append(table);
  }
}

/** Category slugs as words: "game-mechanics" → "Game mechanics". */
export function categoryLabel(slug: string): string {
  const special: Record<string, string> = {
    worldgen: "World generation",
    "kitchen-sink": "Kitchen sink",
    pbr: "PBR",
    potato: "Potato (very low-end)",
    "path-tracing": "Path tracing",
    "core-shaders": "Core shaders",
  };
  if (special[slug]) return special[slug];
  const words = slug.replace(/-/g, " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}
