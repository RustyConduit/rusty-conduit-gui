<script lang="ts">
  /** The sign-in a Proxy asks its clients for (`inbound_auth`). */
  import { api, errorMessage } from "../api";
  import { store } from "../stores.svelte";
  import type { Proxy, ProxyInboundAuth } from "../types";
  import { credentialError, NO_PASSWORD } from "../validate";

  const uid = $props.id();
  const proxy = $derived(store.proxyDraft as Proxy);
  const auth = $derived(proxy.inbound_auth);
  const errors = $derived(store.proxyDraftErrors);
  const hasPassword = $derived(auth !== null && auth.password_secret_ref !== NO_PASSWORD);
  const vaultReady = $derived(store.vault.initialized && store.vault.unlocked);

  // Held only until submit, then cleared before the request is awaited.
  let password = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);

  function setAuth(edit: (auth: ProxyInboundAuth | null) => ProxyInboundAuth | null) {
    store.updateProxyDraft((p) => ({ ...p, inbound_auth: edit(p.inbound_auth) }));
  }

  function toggle(on: boolean) {
    password = "";
    error = null;
    setAuth(() => (on ? { username: "", password_secret_ref: NO_PASSWORD } : null));
  }

  async function savePassword(event: SubmitEvent) {
    event.preventDefault();
    if (!password || saving) return;
    error = credentialError("password", password);
    if (error) return;
    const value = password;
    const id = store.selectedProxyId;
    password = "";
    saving = true;
    try {
      // Always a new record: passing `existing` would change the saved Proxy right away, before
      // this edit is saved.
      const { secret_ref } = await api.setPasswordSecret(value);
      if (store.selectedProxyId === id && store.proxyDraft?.inbound_auth) {
        setAuth((current) => current && { ...current, password_secret_ref: secret_ref });
      } else {
        await api.deleteSecret(secret_ref);
      }
    } catch (e) {
      error = errorMessage(e);
    } finally {
      saving = false;
    }
  }
</script>

<section class="card" aria-labelledby={`${uid}-sign-in`}>
  <h2 id={`${uid}-sign-in`}>Client sign-in</h2>
  <label class="check">
    <input type="checkbox" checked={auth !== null} onchange={(e) => toggle(e.currentTarget.checked)} />
    Require sign-in
    <small class="muted">apps must send this user name and password to use the proxy</small>
  </label>

  {#if auth}
    <div class="field-row">
      <div class="field grow">
        <label class="field">
          User name
          <input
            value={auth.username}
            autocomplete="off"
            spellcheck="false"
            aria-invalid={!!errors["listeners.auth_username"]}
            aria-describedby={errors["listeners.auth_username"] ? `${uid}-user-error` : undefined}
            oninput={(e) => {
              const username = e.currentTarget.value;
              setAuth((current) => current && { ...current, username });
            }}
          />
        </label>
        {#if errors["listeners.auth_username"]}
          <span id={`${uid}-user-error`} class="field-error">{errors["listeners.auth_username"]}</span>
        {/if}
      </div>
    </div>
    <form class="inline-form" onsubmit={savePassword}>
      {#if hasPassword}<span class="pill ok">Saved password</span>{/if}
      <input
        type="password"
        bind:value={password}
        autocomplete="new-password"
        spellcheck="false"
        disabled={!vaultReady || saving}
        aria-label={hasPassword ? "Replacement client password" : "Client password"}
        aria-describedby={errors["listeners.auth_password"] ? `${uid}-password-error` : undefined}
        placeholder={hasPassword ? "Replacement password" : "Password"}
        oninput={() => (error = null)}
      />
      <button type="submit" disabled={!password || !vaultReady || saving}>
        {saving ? "Saving…" : hasPassword ? "Replace" : "Save password"}
      </button>
    </form>
    {#if errors["listeners.auth_password"]}
      <p id={`${uid}-password-error`} class="field-error">{errors["listeners.auth_password"]}</p>
    {/if}
    {#if !vaultReady}<p class="muted">Unlock the vault in Key Vault to save a password.</p>{/if}
    {#if error}<p class="reason" role="alert">{error}</p>{/if}
    <p class="muted">
      Works for HTTP and SOCKS5. SOCKS4 has no passwords, so SOCKS4 clients are refused. A running
      proxy uses a change after a restart. The password is sent unencrypted, so it is no protection
      on a network you do not trust.
    </p>
  {/if}
</section>
