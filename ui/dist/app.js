let apiToken =
  sessionStorage.getItem("naad_api_token") ||
  document.querySelector('meta[name="naad-api-token"]')?.content ||
  "";

async function api(path, options = {}) {
  const headers = { "Content-Type": "application/json", ...(options.headers || {}) };
  if (apiToken) {
    headers["X-Naad-Token"] = apiToken;
  }
  const res = await fetch(path, {
    ...options,
    headers,
  });
  if (!res.ok && res.status !== 204) {
    const err = await res.json().catch(() => ({}));
    throw new Error(err.error || res.statusText);
  }
  if (res.status === 204) return null;
  return res.json();
}

function setPill(listening) {
  const el = document.getElementById("status-pill");
  const map = {
    listening: ["Listening", "listening"],
    paused: ["Paused", ""],
    processing: ["Processing", "listening"],
  };
  const key = (listening || "paused").toLowerCase();
  const [label, cls] = map[key] || ["Paused", ""];
  el.textContent = label;
  el.className = "pill " + cls;
}

async function refreshStatus() {
  const st = await api("/api/status");
  if (st.api_token) {
    apiToken = st.api_token;
    sessionStorage.setItem("naad_api_token", apiToken);
  }
  setPill(st.listening);
  const banner = document.getElementById("offline-banner");
  if (st.degraded_mode) {
    banner.hidden = false;
    banner.textContent =
      "Degraded mode — extraction or STT is limited. Check Ollama and tinyasr models (see docs/INSTALLATION.md).";
    banner.className = "muted warn";
  } else if (st.offline_local_mode) {
    banner.hidden = false;
    banner.textContent = "Limited AI stack — configure tinyasr + Ollama for full local intelligence.";
    banner.className = "muted";
  } else {
    banner.hidden = false;
    banner.textContent = "Local AI active — audio and inference stay on this device.";
    banner.className = "muted ok";
  }
  const ready = `STT: ${st.stt}${st.stt_ready ? "" : " (not ready)"} · LLM: ${st.llm}${st.llm_ready ? "" : " (not ready)"}`;
  document.getElementById("providers").textContent = ready;
}

async function refreshTimeline() {
  const rows = await api("/api/timeline");
  const root = document.getElementById("timeline");
  root.innerHTML = "";
  for (const row of rows) {
    const div = document.createElement("div");
    div.className = "entry " + (row.source === "me" ? "me" : "meeting");
    const when = new Date(row.started_at).toLocaleString();
    const who = row.source === "me" ? "Me" : "Meeting";
    div.innerHTML = `<div class="meta">${when} · ${who}</div><div>${escapeHtml(row.text)}</div>`;
    root.appendChild(div);
  }
  if (!rows.length) {
    root.innerHTML = '<p class="muted">No captures yet. Press Listen to start.</p>';
  }
}

async function refreshTasks() {
  const tasks = await api("/api/tasks");
  const ul = document.getElementById("tasks");
  ul.innerHTML = "";
  for (const t of tasks) {
    const li = document.createElement("li");
    li.innerHTML = `<span>${escapeHtml(t.title)}</span>`;
    const btn = document.createElement("button");
    btn.textContent = "Done";
    btn.type = "button";
    btn.onclick = async () => {
      await api(`/api/tasks/${t.id}/complete`, { method: "POST" });
      refreshTasks();
    };
    li.appendChild(btn);
    ul.appendChild(li);
  }
  if (!tasks.length) ul.innerHTML = '<li class="muted">No pending tasks</li>';
}

async function refreshEvents() {
  const events = await api("/api/events");
  const ul = document.getElementById("events");
  ul.innerHTML = "";
  for (const e of events) {
    const li = document.createElement("li");
    const when = new Date(e.starts_at).toLocaleString();
    li.textContent = `${when} — ${e.title}`;
    ul.appendChild(li);
  }
  if (!events.length) ul.innerHTML = '<li class="muted">No upcoming events</li>';
}

function escapeHtml(s) {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

document.getElementById("btn-start").onclick = async () => {
  await api("/api/listen/start", { method: "POST" });
  refreshStatus();
};

document.getElementById("btn-pause").onclick = async () => {
  await api("/api/listen/pause", { method: "POST" });
  refreshStatus();
};

document.getElementById("btn-digest").onclick = async () => {
  await api("/api/summaries/generate", {
    method: "POST",
    body: JSON.stringify({ kind: "evening" }),
  });
  alert("Evening digest generated (check notifications and data/summaries).");
};

document.getElementById("ask-form").onsubmit = async (e) => {
  e.preventDefault();
  const q = document.getElementById("ask-input").value.trim();
  if (!q) return;
  const resp = await api("/api/ask", { method: "POST", body: JSON.stringify({ question: q }) });
  document.getElementById("ask-output").textContent = resp.answer;
};

async function boot() {
  try {
    if (!apiToken) {
      try {
        const boot = await fetch("/api/setup/bootstrap");
        if (boot.ok) {
          const data = await boot.json();
          if (data.api_token) {
            apiToken = data.api_token;
            sessionStorage.setItem("naad_api_token", apiToken);
          }
        }
      } catch {
        /* onboarding may be complete */
      }
    }
    const setup = await api("/api/setup/status");
    if (!setup.onboarding_complete) {
      window.location.href = "/setup.html";
      return;
    }
    await refreshStatus();
    await Promise.all([refreshTimeline(), refreshTasks(), refreshEvents()]);
  } catch (err) {
    document.getElementById("status-pill").textContent = "Offline";
    console.error(err);
  }
  setInterval(refreshTimeline, 8000);
  setInterval(refreshStatus, 5000);
}

boot();