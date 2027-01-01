<script lang="ts" module>
  export type IconName =
    | "topology"
    | "routing"
    | "upstream"
    | "listeners"
    | "shield"
    | "shield-check"
    | "shield-off"
    | "lock"
    | "unlock"
    | "key"
    | "tunnel"
    | "ports"
    | "keepalive"
    | "sliders"
    | "logs"
    | "compass"
    | "activity"
    | "play"
    | "stop"
    | "refresh"
    | "save"
    | "plus"
    | "copy"
    | "check"
    | "search"
    | "hosts"
    | "library"
    | "about"
    | "import-export"
    | "monitor"
    | "moon"
    | "sun"
    | "globe"
    | "chevron-down"
    | "chevron-right"
    | "external"
    | "arrow-right";
</script>

<script lang="ts">
  interface Props {
    name: IconName;
    size?: number;
    class?: string;
  }

  let { name, size = 15, class: className = "" }: Props = $props();
</script>

<svg
  class={`rc-icon ${className}`.trim()}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.85"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === "topology"}
    <circle cx="5" cy="12" r="2.5" />
    <circle cx="19" cy="6" r="2.5" />
    <circle cx="19" cy="18" r="2.5" />
    <path d="M7.5 11.2 16.5 7M7.5 12.8 16.5 17" />
  {:else if name === "routing"}
    <polyline points="16 3 21 3 21 8" />
    <line x1="4" y1="20" x2="21" y2="3" />
    <polyline points="21 16 21 21 16 21" />
    <line x1="15" y1="15" x2="21" y2="21" />
    <line x1="4" y1="4" x2="9" y2="9" />
  {:else if name === "upstream" || name === "hosts"}
    <rect x="3" y="4" width="18" height="6" rx="1.5" />
    <rect x="3" y="14" width="18" height="6" rx="1.5" />
    <circle cx="7" cy="7" r="0.8" fill="currentColor" stroke="none" />
    <circle cx="7" cy="17" r="0.8" fill="currentColor" stroke="none" />
  {:else if name === "listeners"}
    <circle cx="12" cy="12" r="2" />
    <path d="M16.2 7.8a6 6 0 0 1 0 8.4M7.8 16.2a6 6 0 0 1 0-8.4M19.1 4.9a10 10 0 0 1 0 14.2M4.9 19.1a10 10 0 0 1 0-14.2" />
  {:else if name === "shield"}
    <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
  {:else if name === "shield-check"}
    <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
    <polyline points="9 12 11 14 15 10" />
  {:else if name === "shield-off"}
    <path d="M19.7 14a6.9 6.9 0 0 0 .3-2V5l-8-3-3.2 1.2" />
    <path d="M4.7 4.7 4 5v7c0 6 8 10 8 10a20 20 0 0 0 5.6-4.4" />
    <line x1="2" y1="2" x2="22" y2="22" />
  {:else if name === "lock"}
    <rect x="4" y="11" width="16" height="10" rx="2" />
    <path d="M8 11V7a4 4 0 0 1 8 0v4" />
  {:else if name === "unlock"}
    <rect x="4" y="11" width="16" height="10" rx="2" />
    <path d="M8 11V7a4 4 0 0 1 7.8-1.2" />
  {:else if name === "key"}
    <circle cx="8" cy="15" r="4" />
    <path d="m11 12 9-9" />
    <path d="m17 6 3 3" />
    <path d="m14 9 2 2" />
  {:else if name === "tunnel"}
    <rect x="3" y="11" width="10" height="8" rx="2" />
    <path d="M5 11V8a3 3 0 0 1 6 0v3M13 15h8m-3-3 3 3-3 3" />
  {:else if name === "ports"}
    <path d="M5 12h14M13 6l6 6-6 6" />
    <circle cx="5" cy="12" r="2" />
  {:else if name === "keepalive" || name === "activity"}
    <polyline points="22 12 18 12 15 20 9 4 6 12 2 12" />
  {:else if name === "sliders"}
    <line x1="4" y1="7" x2="20" y2="7" />
    <circle cx="9" cy="7" r="2" fill="var(--surface)" />
    <line x1="4" y1="17" x2="20" y2="17" />
    <circle cx="15" cy="17" r="2" fill="var(--surface)" />
  {:else if name === "logs"}
    <polyline points="4 17 10 11 4 5" />
    <line x1="12" y1="19" x2="20" y2="19" />
  {:else if name === "compass"}
    <circle cx="12" cy="12" r="9" />
    <polygon points="16.2 7.8 14 14 7.8 16.2 10 10 16.2 7.8" />
  {:else if name === "play"}
    <polygon points="6 4 20 12 6 20 6 4" fill="currentColor" stroke="none" />
  {:else if name === "stop"}
    <rect x="5" y="5" width="14" height="14" rx="2.5" fill="currentColor" stroke="none" />
  {:else if name === "refresh"}
    <path d="M21 12a9 9 0 1 1-2.64-6.36" />
    <polyline points="21 3 21 9 15 9" />
  {:else if name === "save"}
    <path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z" />
    <polyline points="17 21 17 13 7 13 7 21" />
    <polyline points="7 3 7 8 15 8" />
  {:else if name === "plus"}
    <line x1="12" y1="5" x2="12" y2="19" />
    <line x1="5" y1="12" x2="19" y2="12" />
  {:else if name === "copy"}
    <rect x="9" y="9" width="11" height="11" rx="2" />
    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
  {:else if name === "check"}
    <polyline points="20 6 9 17 4 12" />
  {:else if name === "search"}
    <circle cx="11" cy="11" r="7" />
    <path d="m20 20-3.5-3.5" />
  {:else if name === "library"}
    <polygon points="12 2 2 7 12 12 22 7 12 2" />
    <polyline points="2 12 12 17 22 12" />
    <polyline points="2 17 12 22 22 17" />
  {:else if name === "about"}
    <circle cx="12" cy="12" r="9" />
    <line x1="12" y1="16" x2="12" y2="12" />
    <circle cx="12" cy="8.2" r="0.8" fill="currentColor" stroke="none" />
  {:else if name === "import-export"}
    <path d="M8 7 12 3l4 4M12 3v12" />
    <path d="M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4" />
  {:else if name === "monitor"}
    <rect x="3" y="4" width="18" height="12" rx="2" />
    <path d="M8 20h8M12 16v4" />
  {:else if name === "moon"}
    <path d="M21 12.8A9 9 0 1 1 11.2 3 7 7 0 0 0 21 12.8z" />
  {:else if name === "sun"}
    <circle cx="12" cy="12" r="4" />
    <path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41" />
  {:else if name === "globe"}
    <circle cx="12" cy="12" r="9" />
    <ellipse cx="12" cy="12" rx="4" ry="9" />
    <line x1="3" y1="12" x2="21" y2="12" />
  {:else if name === "chevron-down"}
    <polyline points="6 9 12 15 18 9" />
  {:else if name === "chevron-right"}
    <polyline points="9 6 15 12 9 18" />
  {:else if name === "external"}
    <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
    <polyline points="15 3 21 3 21 9" />
    <line x1="10" y1="14" x2="21" y2="3" />
  {:else if name === "arrow-right"}
    <line x1="5" y1="12" x2="19" y2="12" />
    <polyline points="13 6 19 12 13 18" />
  {/if}
</svg>

<style>
  .rc-icon {
    flex: none;
    display: inline-block;
    vertical-align: middle;
  }
</style>
