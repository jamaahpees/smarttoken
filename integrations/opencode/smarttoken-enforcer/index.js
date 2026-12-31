/**
 * SmartToken global OpenCode enforcer plugin.
 *
 * When SmartToken is ON (local API reachable and not paused), every user
 * prompt triggers a local recall and injects an enforcement context into the
 * model request so the agent must use SmartToken tools and report outcomes
 * with evidence. When SmartToken is OFF, paused, or unreachable, every hook
 * is a silent fail-open no-op.
 */

export const PLUGIN_ID = "smarttoken-enforcer";

function normalizeBase(value) {
  return String(value || "http://127.0.0.1:4317").replace(/\/+$/, "");
}

export function formatEnforcementContext(status, recall) {
  const hits = Array.isArray(recall?.hits) ? recall.hits.slice(0, 3) : [];
  const lines = [
    "## SmartToken enforcement (ON)",
    "SmartToken is active for this request. You MUST use SmartToken: call `suggest_routes` or `recall_route` before coding, follow recalled verified steps, run verification, then call `report_outcome` with real evidence. Never claim verified without evidence. If SmartToken is paused or off, ignore this block.",
    `Server: ${status?.name || "SmartToken"} ${status?.version || ""} · root ${status?.root || "-"} · routes ${status?.routes ?? 0} · paused=${Boolean(status?.paused)}`,
  ];
  if (hits.length > 0) {
    lines.push("Recalled routes (top 3):");
    hits.forEach((hit, index) => {
      const route = hit?.route || {};
      const sig = String(route.problem_sig || "").replace(/\s+/g, " ").trim();
      lines.push(
        `${index + 1}. [${route.status || "unknown"}] ${sig} (${route.id || "?"}) score=${Number(hit?.score || 0).toFixed(2)}`,
      );
      if (route.verify_cmd) lines.push(`   verify: ${String(route.verify_cmd).slice(0, 160)}`);
      const body = String(route.body || "").replace(/\s+/g, " ").trim();
      if (body) lines.push(`   excerpt: ${body.slice(0, 220)}`);
    });
  } else {
    lines.push("No matching routes yet. After solving, save a draft with `save_route` and verify it with evidence.");
  }
  return lines.join("\n").slice(0, 2400);
}

export function createSmartTokenPlugin(overrides = {}) {
  const apiBase = normalizeBase(overrides.apiBase ?? process.env.SMARTTOKEN_URL);
  const fetchFn = overrides.fetchFn ?? (typeof fetch === "function" ? fetch.bind(globalThis) : null);
  const timeoutMs = Math.max(50, Number(overrides.timeoutMs ?? process.env.SMARTTOKEN_HOOK_TIMEOUT_MS ?? 900) || 900);
  const sessions = new Map();
  let statusCache = { at: 0, on: false, status: null };

  async function requestJson(path, init = {}, timeout = timeoutMs) {
    if (!fetchFn) return null;
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeout);
    try {
      const res = await fetchFn(`${apiBase}${path}`, {
        ...init,
        headers: { "Content-Type": "application/json", ...(init.headers || {}) },
        signal: controller.signal,
      });
      if (!res || !res.ok) return null;
      return await res.json();
    } catch {
      return null;
    } finally {
      clearTimeout(timer);
    }
  }

  async function getStatus(force = false) {
    const now = Date.now();
    if (!force && now - statusCache.at < 1000) return statusCache.status;
    const status = await requestJson("/api/v1/status", { method: "GET" }, Math.min(timeoutMs, 600));
    const on = Boolean(status && status.runtime && status.runtime.server === "running" && status.paused !== true);
    statusCache = { at: now, on, status };
    return status;
  }

  async function isOn(force = false) {
    await getStatus(force);
    return statusCache.on;
  }

  async function buildContext(promptText) {
    const status = await getStatus(true);
    if (!statusCache.on) return "";
    const query = String(promptText || "").replace(/\s+/g, " ").trim().slice(0, 600);
    if (!query) return "";
    const recall = await requestJson("/api/v1/recall", {
      method: "POST",
      body: JSON.stringify({ query, budget_tokens: 1200, limit: 3 }),
    });
    return formatEnforcementContext(status, recall);
  }

  function remember(sessionID, text) {
    if (!sessionID) return;
    if (!text) {
      sessions.delete(sessionID);
      return;
    }
    sessions.set(sessionID, text);
    if (sessions.size > 200) {
      const first = sessions.keys().next().value;
      if (first !== undefined) sessions.delete(first);
    }
  }

  async function setup(ctx) {
    const registrations = [];
    const guard = async (register) => {
      try {
        const reg = await register();
        if (reg && typeof reg.dispose === "function") registrations.push(reg);
      } catch {
        /* fail-open: plugin must never brick OpenCode */
      }
    };

    await guard(() =>
      ctx.session.hook("prompt", async (input) => {
        try {
          const sessionID = String(input?.sessionID || "");
          const text = String(input?.prompt?.text || "");
          if (!sessionID || !text.trim()) return;
          const context = await buildContext(text);
          remember(sessionID, context);
        } catch {
          /* fail-open */
        }
      }),
    );

    const inject = async (input) => {
      try {
        const sessionID = String(input?.sessionID || "");
        if (!sessionID || !Array.isArray(input?.system)) return;
        const text = sessions.get(sessionID);
        if (!text) return;
        if (!(await isOn(false))) {
          sessions.delete(sessionID);
          return;
        }
        input.system.push({ type: "text", text });
      } catch {
        /* fail-open */
      }
    };
    await guard(() => ctx.session.hook("context", inject));
    await guard(() => ctx.session.hook("compaction", inject));

    return () => {
      sessions.clear();
      for (const reg of registrations) {
        try {
          void reg.dispose();
        } catch {
          /* ignore */
        }
      }
    };
  }

  return { id: PLUGIN_ID, setup, buildContext, isOn };
}

export default createSmartTokenPlugin();
