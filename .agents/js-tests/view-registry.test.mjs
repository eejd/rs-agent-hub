import { describe, expect, it, vi } from "vitest";
import { setViews, views } from "../../web/router.mjs";

describe("view registry", () => {
  it("draws registered navigation and omits views not registered", () => {
    document.body.insertAdjacentHTML("beforeend", '<div class="rail-nav"></div><div class="rail-foot"><div id="rail-sync"></div></div><nav class="tabbar"></nav>');
    const screen = vi.fn();
    setViews([{ id: "sample", route: "#/sample", label: "Sample", icon: "M0 0", places: ["rail", "tab"], screen }]);
    expect(document.querySelector('.rail-nav a').getAttribute('href')).toBe('#/sample');
    expect(document.querySelector('.tabbar a').textContent.trim()).toBe('Sample');
    expect(views[0].screen).toBe(screen);
    expect(document.querySelector('.rail-foot a')).toBeNull();
  });
});
