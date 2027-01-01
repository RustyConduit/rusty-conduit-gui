<script lang="ts">
  import { ApiError, api, errorMessage } from "../api";
  import { externalTomlUpstream } from "../format";
  import { NEW_SESSION_ID, store } from "../stores.svelte";
  import type {
    AirSwitchPreview,
    CliTomlFormat,
    ExternalTomlChange,
    PickedFile,
    Proxy,
    ProxySaveResult,
    TomlExportResult,
  } from "../types";
  import BrowseButton from "./BrowseButton.svelte";

  const uid = $props.id();

  const TOML_FILES = [{ name: "CLI config", extensions: ["toml"] }];
  const BAK_FILES = [{ name: "AirSwitch / ZeroOmega / SwitchyOmega backup", extensions: ["bak", "json"] }];
  const FORMATS: { value: CliTomlFormat; label: string }[] = [
    { value: "rusty-conduit", label: "rusty-conduit (direct, no upstreams or rules)" },
    { value: "rusty-conduit-ssh", label: "rusty-conduit-ssh (through one Tunnel)" },
    { value: "rusty-conduit-switch", label: "rusty-conduit-switch (profiles and rules)" },
  ];
  // Matches the watcher's clamp in `conduit-runtime`.
  const MIN_DEBOUNCE_MS = 250;
  const MAX_DEBOUNCE_MS = 10_000;

  const plural = (count: number, noun: string) => `${count} ${noun}${count === 1 ? "" : "s"}`;

  const draft = $derived(store.proxyDraft as Proxy);
  const source = $derived(draft.source);
  const proxyId = $derived(store.selectedProxyId);
  /** Only a saved Proxy can be linked, exported, or imported into. */
  const saved = $derived(proxyId !== null && proxyId !== NEW_SESSION_ID);
  /** These tools act on the saved Proxy, so unsaved edits would be lost or ignored. */
  const blockedReason = $derived(
    !saved
      ? "Save this Proxy first."
      : store.proxyDirty
        ? "Save or discard your unsaved changes first."
        : null,
  );

  /** What the linked file asks for that this Proxy does not use yet. Nothing of the file is in use. */
  const pending = $derived(store.selectedProxy?.snapshot.pending_external_toml ?? null);
  const SETTING_LABELS: Record<ExternalTomlChange["setting"], string> = {
    http_access_log: "Write the HTTP access log to",
    socks_log: "Write the SOCKS log to",
    password_file: "Read a password from the file",
    password_env: "Read a password from the environment variable",
  };

  // External TOML link.
  let linkFile = $state.raw<PickedFile | null>(null);
  let debounceMs = $state(500);
  // Export.
  let exportFormat = $state<CliTomlFormat>("rusty-conduit-switch");
  let exportFile = $state.raw<PickedFile | null>(null);
  let exported = $state.raw<TomlExportResult | null>(null);
  let copied = $state(false);
  // AirSwitch import into this Proxy.
  let bakFile = $state.raw<PickedFile | null>(null);
  let bakPreview = $state.raw<AirSwitchPreview | null>(null);

  let busy = $state<"link" | "export" | "import" | null>(null);
  let errors = $state<{ link?: string; export?: string; import?: string }>({});
  let messages = $state<{ link?: string; export?: string; import?: string }>({});

  // Results belong to one Proxy: switching Proxies clears them.
  $effect(() => {
    void proxyId;
    exported = null;
    bakPreview = null;
    errors = {};
    messages = {};
  });

  async function run(area: "link" | "export" | "import", action: () => Promise<void>) {
    busy = area;
    errors = { ...errors, [area]: undefined };
    messages = { ...messages, [area]: undefined };
    try {
      await action();
    } catch (failure) {
      errors = { ...errors, [area]: errorMessage(failure) };
    } finally {
      busy = null;
    }
  }

  function reloadNote(reloaded: boolean, reloadError: string | null): string {
    if (reloadError) return ` The running Proxy kept its old routing: ${reloadError}`;
    return reloaded ? " The running Proxy picked it up." : "";
  }

  /** What to say after the linked file was read. */
  function readNote(done: string, result: ProxySaveResult): string {
    return result.snapshot.pending_external_toml
      ? "The file needs your approval. None of its new settings are in use yet."
      : `${done}${reloadNote(result.reloaded, result.reload_error)}`;
  }

  // ---- Config source & External TOML link ----

  function link(event: SubmitEvent) {
    event.preventDefault();
    if (blockedReason || busy || !proxyId || !linkFile) return;
    const { token } = linkFile;
    const ms = Math.round(Number(debounceMs));
    if (!Number.isFinite(ms) || ms < MIN_DEBOUNCE_MS || ms > MAX_DEBOUNCE_MS) {
      errors = { ...errors, link: `Debounce must be ${MIN_DEBOUNCE_MS}–${MAX_DEBOUNCE_MS} ms.` };
      return;
    }
    const id = proxyId;
    void run("link", async () => {
      const result = await api.linkProxyExternalToml(id, token, ms);
      await store.applyProxySourceChange(result);
      messages = { ...messages, link: readNote("Linked.", result) };
    });
  }

  function reloadNow() {
    if (blockedReason || busy || !proxyId) return;
    const id = proxyId;
    void run("link", async () => {
      const result = await api.reloadProxyExternalToml(id);
      await store.applyProxySourceChange(result);
      messages = { ...messages, link: readNote("Reloaded from the file.", result) };
    });
  }

  function approvePending() {
    if (blockedReason || busy || !proxyId || !pending) return;
    const [id, pendingId] = [proxyId, pending.id];
    void run("link", async () => {
      const result = await api.approveExternalTomlChanges(id, pendingId);
      await store.applyProxySourceChange(result);
      const changed = result.snapshot.pending_external_toml !== null;
      messages = {
        ...messages,
        link: changed
          ? "The file changed in the meantime, so nothing was applied. Check what it asks for now."
          : readNote("Approved and applied.", result),
      };
    });
  }

  function dismissPending() {
    if (busy || !proxyId || !pending) return;
    const [id, pendingId] = [proxyId, pending.id];
    void run("link", async () => {
      await api.dismissExternalTomlChanges(id, pendingId);
      await store.refresh();
      messages = {
        ...messages,
        link: "Dismissed. The current settings are kept until the file changes or is read again.",
      };
    });
  }

  function unlink() {
    if (blockedReason || busy || !proxyId) return;
    const id = proxyId;
    void run("link", async () => {
      const result = await api.unlinkProxyExternalToml(id);
      await store.applyProxySourceChange(result);
      messages = { ...messages, link: "Switched to Managed. The current settings are kept and edited in the app." };
    });
  }

  // ---- Export CLI config.toml ----

  function previewToml() {
    if (!saved || busy || !proxyId) return;
    const id = proxyId;
    const format = exportFormat;
    void run("export", async () => {
      exported = await api.exportProxyToml(id, format);
    });
  }

  function copyToml() {
    if (!saved || busy || !proxyId) return;
    const id = proxyId;
    const format = exportFormat;
    void run("export", async () => {
      const result = await api.exportProxyToml(id, format);
      exported = result;
      try {
        await navigator.clipboard.writeText(result.toml);
        copied = true;
        setTimeout(() => (copied = false), 1500);
      } catch {
        errors = { ...errors, export: "The clipboard is not available. Select the text below and copy it." };
      }
    });
  }

  function saveToml(event: SubmitEvent) {
    event.preventDefault();
    if (!saved || busy || !proxyId || !exportFile) return;
    const { token, displayName } = exportFile;
    const id = proxyId;
    const format = exportFormat;
    void run("export", async () => {
      const result = await api.exportProxyToml(id, format, token);
      exported = result;
      messages = { ...messages, export: `Saved to ${result.path ?? displayName} (owner-only).` };
    });
  }

  // ---- Import AirSwitch .bak into this Proxy ----

  function previewBak(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !bakFile) return;
    const { token } = bakFile;
    bakPreview = null;
    void run("import", async () => {
      bakPreview = await api.previewAirswitchImport(token);
    });
  }

  function commitBak() {
    if (blockedReason || busy || !proxyId || !bakPreview || !bakFile) return;
    const id = proxyId;
    const { token } = bakFile;
    const needsVault = bakPreview.extracted_password_count > 0;
    const importNow = () =>
      void run("import", async () => {
        try {
          const result = await api.commitAirswitchImport(token, null, id);
          await store.openImported(result.proxy);
          bakPreview = null;
          messages = {
            ...messages,
            import: `Imported into this Proxy${result.stored_passwords ? `; ${plural(result.stored_passwords, "password")} stored in the Vault` : ""}.${result.warnings.length ? ` ${result.warnings.join(" ")}` : ""}`,
          };
        } catch (failure) {
          if (failure instanceof ApiError && failure.code === "vault_locked") {
            store.runUnlocked(importNow);
            errors = { ...errors, import: "Unlock the vault to store the imported passwords." };
            return;
          }
          throw failure;
        }
      });
    if (needsVault) store.runUnlocked(importNow);
    else importNow();
  }
</script>

<section class="card" aria-labelledby={`${uid}-source`}>
  <h2 id={`${uid}-source`}>Config source</h2>
  {#if source === "managed"}
    <p><span class="pill ok">Managed</span> <span class="muted">This Proxy is edited in the app and saved with its settings.</span></p>
    <form onsubmit={link} autocomplete="off" aria-labelledby={`${uid}-link`}>
      <h3 id={`${uid}-link`}>Link to External TOML</h3>
      <p class="muted">
        Read this Proxy's settings from a CLI <code>config.toml</code>. Edits made to the file outside the app
        are applied live. Its name, enabled, autostart, and MITM settings stay in the app. Log files, password
        files, and password variables that the file names are used only after you approve them.
      </p>
      <BrowseButton
        mode="open"
        title="Link TOML file"
        label="File"
        placeholder="Choose a config.toml"
        filters={TOML_FILES}
        file={linkFile}
        onPick={(file) => (linkFile = file)}
      />
      <label class="field">
        <span>Debounce <small class="muted">ms, {MIN_DEBOUNCE_MS}–{MAX_DEBOUNCE_MS}</small></span>
        <input type="number" min={MIN_DEBOUNCE_MS} max={MAX_DEBOUNCE_MS} step="50" bind:value={debounceMs} />
      </label>
      <div class="form-actions">
        <button type="submit" class="primary" disabled={!!blockedReason || busy !== null || !linkFile}>
          Link to External TOML
        </button>
      </div>
    </form>
  {:else}
    <p><span class="pill busy">External TOML</span> <span class="muted">Read from a file and reloaded when it changes.</span></p>
    <dl class="fact-list">
      <dt>File</dt>
      <dd><code>{source.external_toml.path}</code></dd>
      <dt>Debounce</dt>
      <dd>{source.external_toml.debounce_ms} ms</dd>
    </dl>
    <p class="warning">
      Edits made to this file outside the app are hot-reloaded live. Changes made here are replaced the next time
      the file changes; unlink to edit in the app.
    </p>
    {#if pending}
      <div class="warning" role="alert" aria-labelledby={`${uid}-pending`}>
        <strong id={`${uid}-pending`}>This file needs your approval</strong>
        <p>
          <code>{pending.path}</code> asks for settings this Proxy does not use yet. Until you approve, none of the
          file's new settings are applied and the Proxy keeps its last ones.
        </p>
        <ul>
          {#each pending.changes as change, index (index)}
            <li>
              {SETTING_LABELS[change.setting]} <code>{change.value}</code>{#if change.upstream}
                {" "}and send it to <code>{externalTomlUpstream(change.upstream)}</code> (upstream
                <code>{change.upstream.name}</code>){/if}
            </li>
          {/each}
        </ul>
        <p>Approve only if you, or someone you trust, made this change.</p>
        <div class="form-actions">
          <button class="primary" onclick={approvePending} disabled={!!blockedReason || busy !== null}>Approve</button>
          <button onclick={dismissPending} disabled={busy !== null}>Dismiss</button>
        </div>
      </div>
    {/if}
    <div class="form-actions">
      <button onclick={reloadNow} disabled={!!blockedReason || busy !== null}>Reload Now</button>
      <button onclick={unlink} disabled={!!blockedReason || busy !== null}>Unlink (Switch to Managed)</button>
    </div>
  {/if}
  {#if blockedReason}<p class="muted">{blockedReason}</p>{/if}
  {#if errors.link}<p class="reason" role="alert">{errors.link}</p>{/if}
  {#if messages.link}<p class="ok-text" role="status">{messages.link}</p>{/if}
</section>

<section class="card" aria-labelledby={`${uid}-export`}>
  <h2 id={`${uid}-export`}>Export CLI <code>config.toml</code></h2>
  <p class="muted">
    Exports the saved Proxy. Passwords are never written: vaulted ones become <code>password_env</code> references
    to set before running the CLI.
  </p>
  <label class="field">
    Format
    <select
      bind:value={exportFormat}
      onchange={() => {
        exported = null;
        errors = { ...errors, export: undefined };
        messages = { ...messages, export: undefined };
      }}
    >
      {#each FORMATS as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </select>
  </label>
  <div class="form-actions">
    <button onclick={previewToml} disabled={!saved || busy !== null}>Preview TOML</button>
    <button onclick={copyToml} disabled={!saved || busy !== null}>{copied ? "Copied" : "Copy TOML"}</button>
  </div>
  <form onsubmit={saveToml} autocomplete="off">
    <BrowseButton
      mode="save"
      title="Save CLI config"
      label="Save to file"
      placeholder="Choose where to save"
      defaultName={exportFile?.displayName ?? "config.toml"}
      filters={TOML_FILES}
      file={exportFile}
      onPick={(file) => (exportFile = file)}
    />
    <div class="form-actions">
      <button type="submit" disabled={!saved || busy !== null || !exportFile}>Save to File</button>
    </div>
  </form>
  {#if !saved}<p class="muted">Save this Proxy first.</p>{:else if store.proxyDirty}<p class="muted">Unsaved changes are not included.</p>{/if}
  {#if errors.export}<p class="reason" role="alert">{errors.export}</p>{/if}
  {#if messages.export}<p class="ok-text" role="status">{messages.export}</p>{/if}
  {#if exported}
    {#if exported.notes.length}
      <div class="warning" role="status">
        <strong>Before running <code>{exported.format}</code></strong>
        <ul>{#each exported.notes as note}<li>{note}</li>{/each}</ul>
      </div>
    {/if}
    <label class="field">
      <span>Preview <small class="muted"><code>{exported.format}</code></small></span>
      <textarea class="toml-preview" readonly rows="14" spellcheck="false" value={exported.toml}></textarea>
    </label>
  {/if}
</section>

<section class="card" aria-labelledby={`${uid}-import`}>
  <h2 id={`${uid}-import`}>Import into this Proxy</h2>
  <p class="muted">
    Replaces this Proxy's upstream profiles and rules with those from an AirSwitch, ZeroOmega, or SwitchyOmega
    <code>.bak</code>. Listeners, MITM, logging, and filter settings stay. Inline passwords are stored in the Vault.
  </p>
  <form onsubmit={previewBak} autocomplete="off">
    <BrowseButton
      mode="open"
      title="Open extension backup"
      label="File"
      placeholder="Choose a .bak file"
      filters={BAK_FILES}
      file={bakFile}
      onPick={(file) => {
        bakFile = file;
        bakPreview = null;
      }}
    />
    <div class="form-actions">
      <button type="submit" disabled={busy !== null || !bakFile}>Preview</button>
    </div>
  </form>
  {#if bakPreview}
    <p>
      {plural(bakPreview.profile_count, "upstream profile")}, {plural(bakPreview.rule_count, "rule")}{bakPreview.extracted_password_count
        ? `, ${plural(bakPreview.extracted_password_count, "password")} to store in the Vault`
        : ""}.
    </p>
    {#if bakPreview.extracted_password_count && !store.vault.unlocked}
      <p class="warning">The vault is locked. You will be asked to unlock it so the passwords can be stored.</p>
    {/if}
    {#if bakPreview.warnings.length}
      <div class="warning" role="status">
        <strong>Not imported</strong>
        <ul>{#each bakPreview.warnings as w}<li>{w}</li>{/each}</ul>
      </div>
    {/if}
    <div class="form-actions">
      <button class="primary" onclick={commitBak} disabled={!!blockedReason || busy !== null}>
        Replace Profiles and Rules
      </button>
    </div>
    {#if blockedReason}<p class="muted">{blockedReason}</p>{/if}
  {/if}
  {#if errors.import}<p class="reason" role="alert">{errors.import}</p>{/if}
  {#if messages.import}<p class="ok-text" role="status">{messages.import}</p>{/if}
</section>

<style>
  .toml-preview {
    width: 100%;
    font-family: var(--mono, ui-monospace, monospace);
    font-size: 12px;
    white-space: pre;
  }
</style>
