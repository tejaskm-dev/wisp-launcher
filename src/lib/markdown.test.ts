import { describe, expect, it } from "vitest";
import { renderMarkdown } from "./markdown";

const render = (source: string) => {
  const box = document.createElement("div");
  box.innerHTML = renderMarkdown(source).html;
  return box;
};

describe("renderMarkdown dressing", () => {
  it("turns quoted Q and A pairs into FAQ cards", () => {
    const box = render("> **Q**: Do I need it on the server?\n>\n> **A**: No, [see here](https://example.com).\n\n> **Q:** More?\n>\n> **A:** Ask us.");
    const cards = box.querySelectorAll('blockquote[data-wisp="faq"]');
    expect(cards).toHaveLength(2);
    const question = cards[0].querySelector('[data-wisp="q"]');
    expect(question?.querySelector('[data-wisp="qa-tag"]')?.textContent).toBe("Q");
    expect(question?.querySelector('[data-wisp="qa-text"]')?.textContent).toBe("Do I need it on the server?");
    expect(cards[0].querySelector('[data-wisp="a"] [data-wisp="qa-text"]')?.textContent).toBe("No, see here.");
    expect(cards[1].querySelector('[data-wisp="a"] [data-wisp="qa-text"]')?.textContent).toBe("Ask us.");
  });

  it("gathers loose Q and A paragraphs into a card, up to the next question", () => {
    const box = render("Q: First?\n\nA: Yes.\n\nMore about it.\n\nQ: Second?\n\nA: No.\n\n## Next");
    const cards = box.querySelectorAll('div[data-wisp="faq"]');
    expect(cards).toHaveLength(2);
    expect(cards[0].querySelectorAll("p")).toHaveLength(3);
    expect(box.querySelector("h2")?.parentElement).toBe(box);
  });

  it("leaves ordinary bold openings alone", () => {
    const box = render("**Quick start**: install it.");
    expect(box.querySelector("[data-wisp]")).toBeNull();
  });

  it("marks rows of badges, callouts, spacers and tables", () => {
    const box = render(
      "[![a](https://cdn.modrinth.com/a.png)](https://a.example)\n[![b](https://cdn.modrinth.com/b.png)](https://b.example)\n\n> [!WARNING]\n> Back up first.\n\n<p>&nbsp;</p>\n\n| a | b |\n|---|---|\n| 1 | 2 |",
    );
    expect(box.querySelector("p")?.getAttribute("data-wisp")).toBe("badges");
    const callout = box.querySelector('blockquote[data-wisp="callout"]');
    expect(callout?.getAttribute("data-kind")).toBe("warning");
    expect(callout?.querySelector('[data-wisp="callout-title"]')?.textContent).toBe("Warning");
    expect(callout?.textContent).not.toContain("[!WARNING]");
    expect(box.querySelector('[data-wisp="spacer"]')).not.toBeNull();
    expect(box.querySelector('[data-wisp="table"] > table')).not.toBeNull();
  });

  it("keeps centring and column alignment", () => {
    const box = render('<p align="center">Hi</p>\n\n| a | b |\n|:-:|--:|\n| 1 | 2 |');
    expect(box.querySelector("p")?.getAttribute("align")).toBe("center");
    expect(box.querySelector("td + td")?.getAttribute("align")).toBe("right");
  });

  it("keeps picture sizes but not addresses outside http", () => {
    const box = render('<img src="https://cdn.modrinth.com/a.png" width="160"> <a href="javascript:alert(1)">x</a>');
    expect(box.querySelector("img")?.getAttribute("width")).toBe("160");
    expect(box.querySelector("a")?.hasAttribute("href")).toBe(false);
  });

  it("still strips anything that could run or restyle", () => {
    const html = renderMarkdown('<p class="x" style="color:red" onclick="alert(1)">Hi</p><script>alert(1)</script>').html;
    expect(html).toBe("<p>Hi</p>");
  });
});
