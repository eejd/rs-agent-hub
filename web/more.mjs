// The More screen. Tab root on a phone for the artifacts list, storage,
// members and tokens, settings, and the permanent sync line.

import { api } from "./api.mjs";
import { esc, paint } from "./dom.mjs";
import { views, viewIcon } from "./router.mjs";
import { shellHTML, shellStageHead } from "./shell-layout.mjs";
import { formatBytes } from "./storage.mjs";
import { relative } from "./time.mjs";
import { refreshSyncDisplay } from "./shell.mjs";

export async function moreScreen(gen) {
  let usage = {};
  let members = [];
  try {
    const [storageRes, membersRes] = await Promise.all([
      api("/api/v1/storage"),
      api("/api/v1/members"),
    ]);
    usage = storageRes || {};
    members = membersRes?.members || [];
  } catch {}

  const nodeLine = [usage.node?.host, usage.node?.mode]
    .filter((part) => typeof part === "string" && part)
    .join(" · ") || "demo · local";

  const storageVal = formatBytes(usage.used_bytes ?? 0);
  const prunableBytes = usage.prunable?.bytes ?? 0;
  const pruneSub = prunableBytes > 0 ? `${formatBytes(prunableBytes)} can be pruned` : "";

  const memberCount = members.length;
  const memberVal = `${memberCount} ${memberCount === 1 ? "member" : "members"}`;
  let newestCall = 0;
  for (const a of members) {
    const t = a.last_seen_at || a.created_at;
    if (t) {
      const ms = new Date(t).getTime();
      if (ms > newestCall) newestCall = ms;
    }
  }
  const memberSub = newestCall ? `last call ${relative(newestCall)}` : "no calls yet";

  const artifactBytes = (usage.projects || []).reduce((sum, p) => sum + (Number(p.artifact_bytes) || 0), 0);
  const values = {
    artifacts: { sub: "every project, newest first", value: formatBytes(artifactBytes) },
    storage: { sub: pruneSub, value: storageVal, prune: true },
    access: { sub: memberSub, value: memberVal },
    settings: { sub: "theme, rows, alerts, sign out", value: "" },
  };
  const chevronRight = `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"></path></svg>`;

  const content = `
    <div class="more-screen">
      <div class="more-gap"></div>
      ${views.filter((view) => view.places.includes("more")).map((view) => {
    const info = values[view.id] || {};
    return `<a class="row more-row" href="${view.route}">
        <span class="more-glyph" aria-hidden="true">${viewIcon(view, 19, true)}</span>
        <span class="more-main grow"><span class="title">${esc(view.label)}</span>
          ${info.sub ? `<span class="more-sub${info.prune ? " more-sub-prune" : ""}">${esc(info.sub)}</span>` : ""}
        </span>
        <span class="more-val${view.id === "artifacts" || view.id === "storage" ? " mono" : ""}">${esc(info.value || "")}</span>
        <span class="more-chevron" aria-hidden="true">${chevronRight}</span>
      </a>`;
  }).join("")}
      <div class="more-sync-line" id="more-sync" role="status" hidden>
        <span class="more-sync-dot" aria-hidden="true"></span>
        <span class="more-sync-text mono"></span>
        <button type="button" class="more-refresh-btn" data-action="more-refresh">Refresh</button>
      </div>
    </div>
  `;

  paint(
    gen,
    shellHTML({
      noIndex: true,
      stageHead: shellStageHead("More", nodeLine),
      // On a desktop the frame is reserved whether or not a pane has content
      // for the control row. A phone reserves nothing, so no empty band.
      stageControls: desktopQuery()?.matches ? CONTROL_ROW : "",
      stageBody: content,
    }),
  );
  // More shows the same sync state the rail does, and no more: healthy means
  // the line is absent here too, with no space reserved for it.
  refreshSyncDisplay();
  watchBreakpoint();
}

const CONTROL_ROW = '<div class="shell-controls"></div>';
const desktopQuery = () => globalThis.matchMedia?.("(min-width: 720px)");
let watched = null;

// The control row is reserved on a desktop and absent on a phone, so the row
// follows the window across the breakpoint without a re-fetch.
function syncControlRow() {
  const stage = document.querySelector(".more-screen")?.closest(".shell-stage");
  if (!stage) return;
  const row = stage.querySelector(":scope > .shell-controls");
  if (desktopQuery().matches && !row) {
    stage.querySelector(":scope > .shell-head, :scope > header")?.insertAdjacentHTML("afterend", CONTROL_ROW);
  } else if (!desktopQuery().matches && row) {
    row.remove();
  }
}

function unwatchBreakpoint() {
  watched?.removeEventListener?.("change", syncControlRow);
  watched = null;
}

// Only the render that is still on screen watches, and leaving More ends it.
function watchBreakpoint() {
  const query = desktopQuery();
  if (!query || !document.querySelector(".more-screen")) return;
  unwatchBreakpoint();
  watched = query;
  query.addEventListener?.("change", syncControlRow);
}

globalThis.addEventListener?.("hashchange", () => {
  if (!/^#\/more(\/|\?|$)/.test(location.hash)) unwatchBreakpoint();
});
