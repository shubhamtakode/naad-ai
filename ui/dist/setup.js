let apiToken = sessionStorage.getItem("naad_api_token") || "";

async function ensureToken() {
  if (apiToken) return;
  const boot = await fetch("/api/setup/bootstrap");
  if (boot.ok) {
    const data = await boot.json();
    if (data.api_token) {
      apiToken = data.api_token;
      sessionStorage.setItem("naad_api_token", apiToken);
    }
  }
}

async function api(path, options = {}) {
  const headers = { "Content-Type": "application/json", ...(options.headers || {}) };
  if (apiToken) headers["X-Naad-Token"] = apiToken;
  const res = await fetch(path, { ...options, headers });
  if (!res.ok && res.status !== 204) {
    const err = await res.json().catch(() => ({}));
    throw new Error(err.error || res.statusText);
  }
  if (res.status === 204) return null;
  return res.json();
}

function setText(id, text) {
  document.getElementById(id).textContent = text;
}

async function refresh() {
  await ensureToken();
  const setup = await api("/api/setup/status");
  setText("data-dir", `Data folder: ${setup.data_dir}`);
  setText(
    "speech-status",
    setup.speech_assets_ready
      ? "Speech pack ready."
      : setup.stt_ready
        ? "Speech engine ready."
        : "Speech pack not installed yet."
  );
  setText(
    "llm-status",
    setup.llm_ready
      ? `Ollama ready (${setup.ollama_model}).`
      : "Ollama not ready — install Ollama and pull a model, or skip for now."
  );
  document.getElementById("btn-speech").disabled = setup.speech_assets_ready && setup.stt_ready;
  if (setup.onboarding_complete) {
    window.location.href = "/";
  }
}

document.getElementById("btn-speech").onclick = async () => {
  const btn = document.getElementById("btn-speech");
  btn.disabled = true;
  setText("speech-status", "Downloading… (may take a minute)");
  try {
    await api("/api/setup/download-speech", { method: "POST", body: "{}" });
    await refresh();
  } catch (e) {
    setText("speech-status", e.message);
    btn.disabled = false;
  }
};

document.getElementById("btn-ollama").onclick = async () => {
  setText("llm-status", "Running ollama pull…");
  const resp = await api("/api/setup/ollama-pull", {
    method: "POST",
    body: JSON.stringify({}),
  });
  if (resp.ok) {
    await refresh();
  } else {
    setText("llm-status", resp.hint || resp.error || "Ollama pull failed");
  }
};

document.getElementById("btn-finish").onclick = async () => {
  const errEl = document.getElementById("setup-error");
  errEl.hidden = true;
  try {
    await api("/api/setup/finish", {
      method: "POST",
      body: JSON.stringify({ skip_ollama: false }),
    });
    sessionStorage.setItem("naad_api_token", apiToken);
    window.location.href = "/";
  } catch (e) {
    errEl.hidden = false;
    errEl.textContent = e.message;
  }
};

refresh().catch((e) => setText("speech-status", e.message));