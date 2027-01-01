<script lang="ts">
  interface Props {
    size?: number;
    class?: string;
  }

  let { size = 24, class: className = "" }: Props = $props();
  const uid = $props.id();
</script>

<svg
  class={className}
  viewBox="0 0 64 64"
  width={size}
  height={size}
  fill="none"
  aria-hidden="true"
>
  <defs>
    <linearGradient id={`${uid}-bg`} x1="6" y1="6" x2="58" y2="58" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#3b82f6" />
      <stop offset="100%" stop-color="#1d4ed8" />
    </linearGradient>
    <linearGradient id={`${uid}-shine`} x1="32" y1="3" x2="32" y2="34" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#ffffff" stop-opacity="0.18" />
      <stop offset="100%" stop-color="#ffffff" stop-opacity="0" />
    </linearGradient>
  </defs>
  <rect x="3" y="3" width="58" height="58" rx="16" fill={`url(#${uid}-bg)`} />
  <rect x="3" y="3" width="58" height="58" rx="16" fill={`url(#${uid}-shine)`} />
  <rect
    x="3.75"
    y="3.75"
    width="56.5"
    height="56.5"
    rx="15.25"
    stroke="#ffffff"
    stroke-opacity="0.16"
    stroke-width="1.5"
  />
  <path d="M10 32h11" stroke="#ffffff" stroke-width="5.5" stroke-linecap="round" />
  <path d="M43 32h11" stroke="#93c5fd" stroke-width="5.5" stroke-linecap="round" />
  <circle cx="32" cy="32" r="11" stroke="#ffffff" stroke-width="5.5" />
  <path
    d="M29.8 27l6.2 5-6.2 5"
    stroke="#2dd4bf"
    stroke-width="3.8"
    stroke-linecap="round"
    stroke-linejoin="round"
  />
</svg>
