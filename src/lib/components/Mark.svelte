<!-- Bildmarke: das „F“ mit schräg ansteigenden Balken. Farbe über currentColor. -->
<script lang="ts">
  let { size = 28 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 1024 1024" aria-hidden="true">
  <rect x="72" y="72" width="880" height="880" rx="200" fill="var(--accent)" />
  <path
    transform="translate(-40 0)"
    d="M360 240 H752 L704 360 H488 V452 H668 L622 566 H488 V784 H360 Z"
    fill="var(--accent-ink)"
  />
</svg>
