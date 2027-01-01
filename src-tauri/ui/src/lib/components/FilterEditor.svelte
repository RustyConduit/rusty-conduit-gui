<script lang="ts">
  import { api, errorMessage } from "../api";
  import { exceptionsFor, hasSubdomains, type ProxyFilterMode } from "../blockLists";
  import type { FilterTestResult, ProxyId } from "../types";
  import { filterRuleError, type FieldErrors } from "../validate";
  import BlockListPicker from "./BlockListPicker.svelte";
  import BlockedSites from "./BlockedSites.svelte";

  type Mode = ProxyFilterMode;

  /** A Proxy's stored mode and its blocklists. */
  interface ProxyLists {
    mode: Mode;
    chosen: readonly string[];
    onMode: (mode: Mode) => void;
    onChange: (chosen: string[]) => void;
    /** The saved Proxy, when it uses lists: only then can they have blocked something. */
    blockedFor: ProxyId | null;
    /** The Filter tab is the open one. */
    visible: boolean;
    running: boolean;
    onAllow: (host: string, includeSubdomains: boolean) => boolean;
    /** Private and local networks are blocked too, which turns every allow rule into an exception. */
    blockPrivate: boolean;
    onBlockPrivate: (on: boolean) => void;
  }

  interface Props {
    title: string;
    scope: "forward" | "reverse" | "global";
    allow: string[];
    block: string[];
    errors: FieldErrors;
    /** Where this list's errors live in `errors`. Defaults to `filters.<scope>.`. */
    errorPrefix?: string;
    onChange: (allow: string[], block: string[]) => void;
    /** Only a Proxy has blocklists. With them the mode is the stored one instead of a guess. */
    lists?: ProxyLists;
  }

  let { title, scope, allow, block, errors, errorPrefix, onChange, lists }: Props = $props();

  const prefix = $derived(errorPrefix ?? `filters.${scope}.`);

  const MODES: { value: Mode; label: string }[] = [
    { value: "off", label: "Disabled" },
    { value: "allow", label: "Allowlist" },
    { value: "block", label: "Blocklist" },
    { value: "block_except", label: "Blocklist + Exceptions" },
  ];

  const uid = $props.id();

  /** Which mode to show while one or both lists are empty. */
  let picked = $state<Mode>("off");
  /** Rules cleared by a mode switch, so switching back in this editor restores them. */
  let stash: { allow: string[]; block: string[] } = { allow: [], block: [] };

  const guessedMode = $derived<Mode>(
    allow.length > 0 && block.length > 0
      ? "block_except"
      : picked === "block_except" && (allow.length > 0 || block.length > 0)
        ? "block_except"
        : allow.length > 0
          ? "allow"
          : block.length > 0
            ? "block"
            : picked,
  );
  const mode = $derived<Mode>(lists ? lists.mode : guessedMode);
  /** The Blocklist modes of a Proxy show the lists in their own card, above the user's rules. */
  const showLists = $derived(!!lists && (mode === "block" || mode === "block_except"));
  /** Derived, so that a change of the other `lists` fields does not drop a test result. */
  const chosen = $derived(lists?.chosen);
  const blockPrivate = $derived(lists?.blockPrivate ?? false);
  const rules = $derived(mode === "allow" ? allow : mode === "block" ? block : []);

  let ruleText = $state("");
  let ruleError = $state<string | null>(null);
  let exceptionText = $state("");
  let exceptionError = $state<string | null>(null);
  let includeSubdomains = $state(true);
  let bulkText = $state("");
  let bulkNote = $state<string | null>(null);
  let target = $state("");
  let testing = $state(false);
  let result = $state.raw<FilterTestResult | null>(null);
  let testError = $state<string | null>(null);
  let testRun = 0;

  const ruleKey = (rule: string) => rule.trim().toLowerCase();

  function setRules(list: "allow" | "block", next: string[]) {
    if (list === "allow") onChange(next, block);
    else onChange(allow, next);
  }

  function setMode(next: Mode) {
    ruleError = null;
    exceptionError = null;
    bulkNote = null;
    if (lists) {
      lists.onMode(next);
      return;
    }
    stash = {
      allow: allow.length > 0 || mode === "allow" || mode === "block_except" ? allow : stash.allow,
      block: block.length > 0 || mode === "block" || mode === "block_except" ? block : stash.block,
    };
    picked = next;
    if (next === "off") onChange([], []);
    else if (next === "allow") onChange(allow.length > 0 ? allow : stash.allow, []);
    else if (next === "block") onChange([], block.length > 0 ? block : stash.block);
    else onChange(allow.length > 0 ? allow : stash.allow, block.length > 0 ? block : stash.block);
  }

  function addRuleTo(list: "allow" | "block", event: SubmitEvent) {
    event.preventDefault();
    const isException = mode === "block_except" && list === "allow";
    const rule = (isException ? exceptionText : ruleText).trim();
    if (!rule) return;
    const problem = filterRuleError(rule);
    if (problem) {
      if (isException) exceptionError = problem;
      else ruleError = problem;
      return;
    }
    const existingList = list === "allow" ? allow : block;
    // A Proxy's plain exception can bring its subdomains, as Allow on a blocked site does.
    if (lists && isException && includeSubdomains && hasSubdomains(rule)) {
      const added = exceptionsFor(rule, true, existingList);
      if (added.length === 0) {
        exceptionError = "That site and its subdomains are already in the list.";
        return;
      }
      setRules(list, [...existingList, ...added]);
      exceptionText = "";
      exceptionError = null;
      return;
    }
    if (existingList.some((existing) => ruleKey(existing) === ruleKey(rule))) {
      const dup = "That rule is already in the list.";
      if (isException) exceptionError = dup;
      else ruleError = dup;
      return;
    }
    picked = mode;
    setRules(list, [...existingList, rule]);
    if (isException) {
      exceptionText = "";
      exceptionError = null;
    } else {
      ruleText = "";
      ruleError = null;
    }
  }

  function removeRuleFrom(list: "allow" | "block", index: number) {
    // Keeps the mode selected when the last rule is removed.
    picked = mode;
    const existingList = list === "allow" ? allow : block;
    setRules(list, existingList.filter((_, i) => i !== index));
  }

  function importBulk(list: "allow" | "block") {
    const existingList = list === "allow" ? allow : block;
    const seen = new Set(existingList.map(ruleKey));
    const added: string[] = [];
    const rejected: string[] = [];
    let duplicates = 0;
    for (const part of bulkText.split(/[\n,]/)) {
      const rule = part.trim();
      if (!rule) continue;
      if (filterRuleError(rule)) rejected.push(rule);
      else if (seen.has(ruleKey(rule))) duplicates += 1;
      else {
        seen.add(ruleKey(rule));
        added.push(rule);
      }
    }
    if (added.length > 0) {
      picked = mode;
      setRules(list, [...existingList, ...added]);
    }
    // Rejected rules stay in the box so they can be corrected.
    bulkText = rejected.join("\n");
    bulkNote =
      `Added ${added.length}, skipped ${duplicates} duplicate${duplicates === 1 ? "" : "s"}` +
      (rejected.length > 0 ? `. ${rejected.length} invalid left below.` : ".");
  }

  async function runTest(event: SubmitEvent) {
    event.preventDefault();
    const run = ++testRun;
    testing = true;
    result = null;
    testError = null;
    try {
      const outcome =
        mode === "block_except"
          ? await api.testFilterRules("block_except", block, target, allow, lists?.chosen, blockPrivate)
          : await api.testFilterRules(mode === "block" ? "block" : "allow", rules, target, undefined, lists?.chosen, blockPrivate);
      if (run === testRun) result = outcome;
    } catch (error) {
      if (run === testRun) testError = errorMessage(error);
    } finally {
      if (run === testRun) testing = false;
    }
  }

  // A result only describes the exact rules and host it was run with.
  $effect(() => {
    void mode;
    void allow;
    void block;
    void chosen;
    void blockPrivate;
    void target;
    testRun += 1;
    testing = false;
    result = null;
    testError = null;
  });
</script>

{#snippet editor()}
  {#if mode === "off"}
    <p class="muted">
      {blockPrivate ? "No other filter. Every public destination is allowed." : "No filter. Every destination is allowed."}
    </p>
  {:else if mode === "block_except"}
    <p class="muted">
      Destinations in the {lists ? "blocklists above and in your own blocklist" : "blocklist"} are blocked unless they match an exception in the allowlist
      (for example, block <code>*.domain.net</code> and allow <code>test.domain.net</code>).
    </p>

    <h3>Blocklist</h3>
    {#if block.length > 0}
      <ul class="rule-list" aria-label={`${title} blocklist rules`}>
        {#each block as rule, index (`${index}:${rule}`)}
          {@const problem = errors[`${prefix}block:${index}`]}
          <li class="rule-chip" class:bad={!!problem} title={problem}>
            {rule}
            <button type="button" aria-label={`Remove ${rule}`} onclick={() => removeRuleFrom("block", index)}>×</button>
          </li>
        {/each}
      </ul>
      {#each block as _rule, index (index)}
        {@const problem = errors[`${prefix}block:${index}`]}
        {#if problem}<span class="field-error">{problem}</span>{/if}
      {/each}
    {/if}
    <form class="inline-form" onsubmit={(e) => addRuleTo("block", e)}>
      <input
        bind:value={ruleText}
        spellcheck="false"
        placeholder="Block IP, CIDR, example.com, or *.example.com"
        aria-label={`Add ${title} blocklist rule`}
        aria-invalid={!!ruleError}
        oninput={() => (ruleError = null)}
      />
      <button type="submit" disabled={!ruleText.trim()}>Add block rule</button>
    </form>
    {#if ruleError}<span class="field-error" role="alert">{ruleError}</span>{/if}

    <h3>Allowlist exceptions</h3>
    {#if allow.length > 0}
      <ul class="rule-list" aria-label={`${title} allowlist exception rules`}>
        {#each allow as rule, index (`${index}:${rule}`)}
          {@const problem = errors[`${prefix}allow:${index}`]}
          <li class="rule-chip" class:bad={!!problem} title={problem}>
            {rule}
            <button type="button" aria-label={`Remove ${rule}`} onclick={() => removeRuleFrom("allow", index)}>×</button>
          </li>
        {/each}
      </ul>
      {#each allow as _rule, index (index)}
        {@const problem = errors[`${prefix}allow:${index}`]}
        {#if problem}<span class="field-error">{problem}</span>{/if}
      {/each}
    {/if}
    <form class="inline-form" onsubmit={(e) => addRuleTo("allow", e)}>
      <input
        bind:value={exceptionText}
        spellcheck="false"
        placeholder="Allow exception, e.g. test.domain.net"
        aria-label={`Add ${title} allowlist exception`}
        aria-invalid={!!exceptionError}
        oninput={() => (exceptionError = null)}
      />
      {#if lists && hasSubdomains(exceptionText)}
        <label class="check subdomains"><input type="checkbox" bind:checked={includeSubdomains} /> Include subdomains</label>
      {/if}
      <button type="submit" disabled={!exceptionText.trim()}>Add exception</button>
    </form>
    {#if exceptionError}<span class="field-error" role="alert">{exceptionError}</span>{/if}
  {:else}
    {@const activeList = mode === "allow" ? "allow" : "block"}
    <p class="muted">
      {mode === "allow"
        ? blockPrivate
          ? "Exceptions to the private network block. Every public destination is allowed as well."
          : "Only these destinations are allowed."
        : showLists ? "These destinations are blocked too." : "These destinations are blocked."}
      {#if rules.length === 0}
        {#if !lists?.chosen.length}An empty list means no filter is active.{:else}The lists above still block.{/if}
      {/if}
    </p>

    {#if rules.length > 0}
      <ul class="rule-list" aria-label={`${title} rules`}>
        {#each rules as rule, index (`${index}:${rule}`)}
          {@const problem = errors[`${prefix}${mode}:${index}`]}
          <li class="rule-chip" class:bad={!!problem} title={problem}>
            {rule}
            <button type="button" aria-label={`Remove ${rule}`} onclick={() => removeRuleFrom(activeList, index)}>×</button>
          </li>
        {/each}
      </ul>
      {#each rules as _rule, index (index)}
        {@const problem = errors[`${prefix}${mode}:${index}`]}
        {#if problem}<span class="field-error">{problem}</span>{/if}
      {/each}
    {/if}

    <form class="inline-form" onsubmit={(e) => addRuleTo(activeList, e)}>
      <input
        bind:value={ruleText}
        spellcheck="false"
        placeholder="IP, CIDR, example.com, or *.example.com"
        aria-label={`Add ${title} rule`}
        aria-invalid={!!ruleError}
        oninput={() => (ruleError = null)}
      />
      <button type="submit" disabled={!ruleText.trim()}>Add rule</button>
    </form>
    {#if ruleError}<span class="field-error" role="alert">{ruleError}</span>{/if}

    <label class="field">
      <span>Bulk paste <small class="muted">one per line or comma separated</small></span>
      <textarea class="code-text" bind:value={bulkText} spellcheck="false"></textarea>
    </label>
    <div class="inline-form">
      <button type="button" disabled={!bulkText.trim()} onclick={() => importBulk(activeList)}>Import rules</button>
      {#if bulkNote}<span class="muted" role="status">{bulkNote}</span>{/if}
    </div>
  {/if}

  <form class="inline-form" onsubmit={runTest}>
    <input
      bind:value={target}
      spellcheck="false"
      placeholder="Test a host, such as api.example.com"
      aria-label={`Test host against ${title} rules`}
    />
    <button type="submit" disabled={testing || !target.trim()}>{testing ? "Testing…" : "Test host"}</button>
  </form>
  <div role="status">
    {#if result}
      {#if result.allowed === true}
        <p><span class="pill ok">Allowed</span> <span class="muted">{result.reason}</span></p>
      {:else if result.allowed === false}
        <p><span class="pill alert">Blocked</span> <span class="muted">{result.reason}</span></p>
      {:else}
        <p class="field-error">{result.reason}</p>
      {/if}
      {#if result.rule_errors.length > 0}
        <ul class="plain-list field-error">
          {#each result.rule_errors as ruleProblem (ruleProblem.index)}
            <li><code>{ruleProblem.rule}</code>: {ruleProblem.message}</li>
          {/each}
        </ul>
      {/if}
    {/if}
    {#if testError}<p class="field-error">Could not test: {testError}</p>{/if}
  </div>
{/snippet}

<section class="card" aria-labelledby={`${uid}-heading`}>
  <h2 id={`${uid}-heading`}>{title}</h2>

  <div class="segmented" role="group" aria-label={`${title} mode`}>
    {#each MODES as option (option.value)}
      <button type="button" aria-pressed={mode === option.value} onclick={() => setMode(option.value)}>
        {option.label}
      </button>
    {/each}
  </div>

  {#if lists}
    <label class="check">
      <input
        type="checkbox"
        checked={blockPrivate}
        onchange={(e) => lists.onBlockPrivate(e.currentTarget.checked)}
      />
      Block private/local networks
      <small class="muted">loopback, 10/8, 172.16/12, 192.168/16, link-local, and other local ranges</small>
    </label>
    {#if blockPrivate && mode === "allow"}
      <p class="warning" role="status">
        This is no longer an allowlist: with private networks blocked, your allow rules are only
        exceptions to that block, and every public destination is allowed. Turn this off to allow
        only your list.
      </p>
    {:else if blockPrivate && mode === "block_except" && allow.length > 0}
      <p class="muted" role="status">
        Your allowlist exceptions also apply here: a private address that matches one is allowed.
      </p>
    {/if}
  {/if}

  {#if !showLists}{@render editor()}{/if}
</section>

{#if lists && showLists}
  <BlockListPicker chosen={lists.chosen} error={errors[`${prefix}block_lists`]} onChange={lists.onChange} />
  {#if lists.blockedFor !== null}
    <BlockedSites proxyId={lists.blockedFor} visible={lists.visible} running={lists.running} onAllow={lists.onAllow} />
  {/if}

  <section class="card" aria-labelledby={`${uid}-own`}>
    <h2 id={`${uid}-own`}>Your own rules</h2>
    {@render editor()}
  </section>
{/if}

<style>
  .subdomains {
    min-height: 28px;
  }
  .subdomains input {
    flex: none;
  }
</style>
