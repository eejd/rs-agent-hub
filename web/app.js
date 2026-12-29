// Agent Hub PWA. A small vanilla single-page app over the REST API.
//
// This is the entry point: it names the screens the router can paint, routes
// the delegated events to the handler that owns each action, and starts the
// freshness stream. Everything else lives in its own module beside this file.

import {
  accessScreen,
  copyToken,
  createMember,
  issueToken,
  memberNameProblem,
  reissueToken,
  revokeToken,
  ungrant,
} from "./members.mjs";
import { api } from "./api.mjs";
import { connectShow, connectSubmit, connectScreen } from "./connect.mjs";
import { phonesScreen } from "./phones.mjs";
import { artifactListScreen } from "./artifact-list.mjs";
import { artifactRoute, pickVersion, squashArtifactVersions, toggleVersionMenu } from "./artifacts.mjs";
import { main, stale } from "./dom.mjs";
import { refreshBadge, startStream } from "./events.mjs";
import { toggleKind } from "./feed.mjs";
import {
  wikiCommentResolve,
  wikiForgetHistory,
  wikiHistoryEarlier,
  wikiInstruction,
  wikiNew,
  wikiPromote,
  wikiReview,
  wikiRevert,
  wikiSave,
  wikiVersionsEarlier,
} from "./wiki.mjs";
import { answer, approve, inbox } from "./inbox.mjs";
import { now } from "./now.mjs";
import "./offline-queue.mjs";
import { installKeys } from "./keys.mjs";
import { moreScreen } from "./more.mjs";
import { savePrefs } from "./prefs.mjs";
import { projectFromHash, projectScreen } from "./project.mjs";
import { projectSettingsScreen } from "./project-settings.mjs";
import { render, resourceRoute, setViews } from "./router.mjs";
import { searchScreen } from "./search.mjs";
import { endSession, pruneSession, sessionInProject } from "./sessions.mjs";
import { notificationsScreen } from "./notifications.mjs";
import { deleteProject, enableNotifications, settingsScreen, signOut } from "./settings.mjs";
import { installShell } from "./shell.mjs";
import { pruneProject, storageScreen } from "./storage.mjs";
import { toast } from "./toast.mjs";

// The legacy per-project addresses feed, sessions and artifacts now live at
// `#/projects/<id>/<segment>`. A hash that names one redirects so a saved
// link keeps working; a bare one lands on the first project. The move waits on
// the projects, so a reader who has gone elsewhere by then is left where they
// are.
const toFirstProject = (segment, gen) => async () => {
  const { projects } = await api("/api/v1/projects");
  if (stale(gen)) return;
  const target = projects.length
    ? `#/projects/${encodeURIComponent(projects[0].id)}/${segment}`
    : "#/projects";
  location.hash = target;
};

setViews([
  { id: "home", route: "#/home", label: "Now", icon: "M 4 13h4l2 3h4l2-3h4 M 5 5h14l1 8v6H4v-6z", places: ["rail", "tab"], screen: (params, gen) => now(gen) },
  // The Inbox's address opens Now showing what needs the reader, so an old
  // link and the badge land on the same asks; an item's own address opens it.
  { id: "inbox", route: "#/inbox", label: "Now", places: [], railCurrent: "home", tabCurrent: "home", screen: (params, gen) => (params.get("open") ? inbox(gen) : now(gen)) },
  { id: "projects", route: "#/projects", label: "Projects", icon: "M 4 7h6l2 2h8v10H4z", places: ["tab"], screen: (params, gen, path) =>
    path.split("/")[3] === "settings" ? projectSettingsScreen(gen, path) : projectScreen(params, gen, path) },
  { id: "feed", route: "#/feed", label: "Feed", places: [], screen: (params, gen) => {
    if (params.get("project")) location.hash = `#/projects/${encodeURIComponent(params.get("project"))}/feed`;
    else toFirstProject("feed", gen)();
  } },
  { id: "sessions", route: "#/sessions", label: "Sessions", places: [], screen: (params, gen) => {
    if (params.get("project")) location.hash = `#/projects/${encodeURIComponent(params.get("project"))}/sessions`;
    else toFirstProject("sessions", gen)();
  } },
  // `#/artifacts` is every project's artifacts in one list, narrowed to one
  // project by `?project=`; `#/artifacts/<id>` opens the artifact in its
  // project's Artifacts shell.
  { id: "artifacts", route: "#/artifacts", label: "Artifacts", icon: "M 12 3.5l8.5 4.5-8.5 4.5L3.5 8z M 3.5 12l8.5 4.5 8.5-4.5 M 3.5 16l8.5 4.5 8.5-4.5", places: ["rail", "more"], tabCurrent: "more", screen: (params, gen, path) => {
    const segments = (path || "").split("/");
    if (segments[2]) return artifactRoute(params, gen, path);
    return artifactListScreen(gen);
  } },
  // `#/session?...` is the address older links carry. A session is read
  // inside its project, so the entry resolves the project and forwards to that
  // project's sessions segment instead of painting a bare detail.
  { id: "session", route: "#/session", label: "Sessions", places: [], screen: (params, gen) => sessionInProject(params, gen) },
  { id: "search", route: "#/search", label: "Search", icon: "M 11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M 16 16l4 4", places: ["rail", "tab"], key: "/", screen: (params, gen) => searchScreen(params.get("q"), gen) },
  { id: "storage", route: "#/storage", label: "Storage", icon: "M 4 7c0-1.6 3.6-3 8-3s8 1.4 8 3-3.6 3-8 3-8-1.4-8-3z M 4 7v10c0 1.6 3.6 3 8 3s8-1.4 8-3V7", moreIcon: '<ellipse cx="12" cy="6" rx="7" ry="3"></ellipse><path d="M5 6v12c0 1.7 3.1 3 7 3s7-1.3 7-3V6"></path><path d="M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3"></path>', places: ["foot", "more"], tabCurrent: "more", screen: (params, gen) => storageScreen(gen) },
  { id: "access", route: "#/access", label: "Members and tokens", title: "Access", icon: "M8 11a4 4 0 1 0 0 8 4 4 0 0 0 0-8z M11 12l9-9M17 6l3 3M15 8l2 2", places: ["more"], tabCurrent: "more", screen: (params, gen) => accessScreen(gen) },
  { id: "settings", route: "#/settings", label: "Settings", icon: "M 12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z M 12 3v2.4M12 18.6V21M3 12h2.4M18.6 12H21M5.6 5.6l1.7 1.7M16.7 16.7l1.7 1.7M18.4 5.6l-1.7 1.7M7.3 16.7l-1.7 1.7", places: ["foot", "more"], tabCurrent: "more", screen: (params, gen) => settingsScreen(gen) },
  { id: "notifications", route: "#/notifications", label: "Notifications", places: [], railCurrent: "settings", tabCurrent: "more", screen: (params, gen) => notificationsScreen(gen) },
  { id: "more", route: "#/more", label: "More", icon: "M4 7h16M4 12h16M4 17h16", stroke: 1.8, places: ["tab"], screen: (params, gen) => moreScreen(gen) },
  { id: "phones", route: "#/phones", label: "Phones", places: [], railCurrent: "settings", tabCurrent: "more", screen: (params, gen) => phonesScreen(gen) },
  { id: "connect", route: "#/connect", label: "Connect", places: [], screen: (params, gen) => connectScreen(params, gen) },
  // `#/id/<id>` is the short address for any resource; the hub names its route.
  { id: "id", route: "#/id", label: "Opening", places: [], screen: (params, gen, path) => resourceRoute(path, gen) },
]);

// What a failed write says. The detail is the hub's own; the sentence around
// it states that the screen is as it was.
const failed = (error) => toast(`Nothing changed: ${error.message}`);

// A write repaints the screen it wrote to, so the control the reader pressed
// is a new node or has gone with the item it acted on. Focus follows it: the
// same control while the item is there, the next item offering the same verb
// once it is not, and the region itself only when neither is left. An action
// that placed focus itself, in a composer or on an undo, keeps it.
function acted(button, work) {
  const { action, id } = button.dataset;
  work.catch(failed).then(() => {
    if (document.activeElement !== main && document.activeElement !== document.body) return;
    const verb = `[data-action="${action}"]`;
    const same = id && main.querySelector(`${verb}[data-id="${CSS.escape(id)}"]`);
    /** @type {HTMLElement} */ ((same || main.querySelector(verb) || main)).focus({ preventScroll: true });
  });
}

main.addEventListener("click", (event) => {
  const button = /** @type {HTMLElement} */ (/** @type {HTMLElement} */ (event.target).closest("[data-action]"));
  if (!button || button.tagName !== "BUTTON") return;
  const { action, id } = button.dataset;
  if (action === "answer") acted(button, answer(id, button));
  if (action === "approve") acted(button, approve(id, button.dataset.summary));
  if (action === "kind") toggleKind(button.dataset.kind, projectFromHash());
  if (action === "end") acted(button, endSession(id, button.dataset.name));
  if (action === "prune") acted(button, pruneSession(id, button.dataset.label));
  if (action === "copy-token") copyToken(button.dataset.token);
  if (action === "more-refresh") acted(button, render());
  if (action === "member-token") acted(button, reissueToken(id, button.dataset.name));
  if (action === "member-issue") acted(button, issueToken(id, button.dataset.name));
  if (action === "member-revoke") acted(button, revokeToken(id, button.dataset.name));
  if (action === "member-ungrant") acted(button, ungrant(id, button.dataset.project));
  if (action === "project-back") projectBack();
  if (action === "wiki-new") wikiNew(button);
  if (action === "wiki-save") acted(button, wikiSave(button));
  if (action === "wiki-review") acted(button, wikiReview(button));
  if (action === "wiki-comment-resolve") wikiCommentResolve(button);
  if (action === "wiki-history-earlier") wikiHistoryEarlier(button);
  if (action === "wiki-versions-earlier") wikiVersionsEarlier(button);
  if (action === "wiki-revert") wikiRevert(button);
  if (action === "wiki-forget-history") wikiForgetHistory(button);
  if (action === "wiki-promote") wikiPromote(button);
  if (action === "wiki-instruction") wikiInstruction(button);
  if (action === "version-toggle") toggleVersionMenu(button);
  if (action === "version-pick") pickVersion(id, button.dataset.version);
  if (action === "version-squash") acted(button, squashArtifactVersions(id, Number(button.dataset.version)));
  if (action === "aside-toggle") {
    const panes = main.querySelector(".panes");
    if (panes) {
      panes.classList.toggle("aside-open");
      const open = panes.classList.contains("aside-open");
      button.setAttribute("aria-expanded", String(open));
    }
  }
  if (action === "aside-prune") {
    const projId = button.dataset.project || id;
    const count = Number(button.dataset.sessions || 0);
    const bytes = Number(button.dataset.bytes || 0);
    acted(button, pruneProject({ project_id: projId, prunable_sessions: count, prunable_bytes: bytes }));
  }
  if (action === "project-delete") acted(button, deleteProject(id));
  if (action === "signout") acted(button, signOut());
  if (action === "notification-enable") acted(button, enableNotifications());
});

function projectBack() {
  if (window.history.length > 1) {
    window.history.back();
    return;
  }
  location.hash = "#/projects";
}

// Search forms live in the top bar and on the Search screen, so the submit
// listener is on the document rather than on the screen region alone.
document.addEventListener("submit", (event) => {
  const form = /** @type {HTMLFormElement} */ (/** @type {HTMLElement} */ (event.target).closest("form[data-action]"));
  if (!form || form.dataset.action !== "search") return;
  event.preventDefault();
  const data = new FormData(form);
  location.hash = `#/search?q=${encodeURIComponent(/** @type {string} */ (data.get("q") || ""))}`;
});

main.addEventListener("submit", (event) => {
  const form = /** @type {HTMLFormElement} */ (/** @type {HTMLElement} */ (event.target).closest("form[data-action]"));
  if (!form || form.dataset.action === "search") return;
  event.preventDefault();
  const data = new FormData(form);
  const action = form.dataset.action;
  if (action === "connect") {
    connectSubmit(form);
  } else if (action === "prefs") {
    savePrefs({
      theme: data.get("theme"),
      density: data.get("density"),
      shortcuts: data.get("shortcuts"),
    });
    render();
  } else if (action === "project") {
    api("/api/v1/projects", {
      method: "POST",
      body: JSON.stringify({ id: data.get("id"), display_name: data.get("display_name") }),
    })
      .then(() => (location.hash = "#/feed"))
      .catch(failed);
  } else if (action === "member-create") {
    const payload = {
      id: String(data.get("id") || "").trim(),
      display_name: String(data.get("display_name") || "").trim(),
    };
    const problem = memberNameProblem(payload.id);
    if (problem) {
      failed(new Error(problem));
      return;
    }
    // The token is issued once, now, and the reveal opens on it directly: the
    // copy promises it, and a mobile create that skipped it left the member
    // with no way in. The member's own screen is where it lands.
    createMember(payload.id, payload.display_name).catch(failed);
  } else if (action === "member-grant") {
    const member = String(data.get("member") || "").trim();
    const project = String(data.get("project") || "").trim();
    api(`/api/v1/members/${encodeURIComponent(member)}/grants`, {
      method: "POST",
      body: JSON.stringify({ project_id: project }),
    })
      .then(() => render())
      .catch(failed);
  }
});

main.addEventListener("change", (event) => {
  if (/** @type {HTMLElement} */ (event.target).dataset.role === "show-token") connectShow(event.target);
  if (/** @type {HTMLElement} */ (event.target).dataset.role === "project") {
    const screen = location.hash.replace(/^#/, "").split("?")[0] || "/feed";
    location.hash = `${screen}?project=${encodeURIComponent(/** @type {HTMLInputElement} */ (event.target).value)}`;
  }
});

const skipLink = document.querySelector(".skip-link");
if (skipLink) {
  skipLink.addEventListener("click", (event) => {
    event.preventDefault();
    main.focus();
  });
}

window.addEventListener("hashchange", render);

if ("serviceWorker" in navigator) {
  // Relative to the document, so the worker's default scope lands on the
  // app root under whatever prefix serves it, not the origin root.
  navigator.serviceWorker.register("sw.js").catch(() => {});
}

installKeys();
installShell();

// The freshness stream nudges a refetch when a write lands; the slow poll is
// the fallback if the stream drops or the browser cannot stream a fetch.
setInterval(() => refreshBadge(), 60000);
startStream();

render();
