<script lang="ts">
	import '../app.css';
	import favicon from '#lib/assets/favicon.svg';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
</script>

<svelte:head>
	<!-- Ikon aplikasi: SVG (modern) + PNG/ICO fallback (Safari & lama) — aset dari scripts/make-favicon.ps1 -->
	<link rel="icon" href={favicon} type="image/svg+xml" sizes="any" />
	<link rel="icon" href="%sveltekit.assets%/favicon-32.png" type="image/png" sizes="32x32" />
	<link rel="icon" href="%sveltekit.assets%/favicon.ico" sizes="32x32" />
	<link rel="apple-touch-icon" href="%sveltekit.assets%/apple-touch-icon.png" sizes="180x180" />
	<meta name="theme-color" content="#f2f4f7" />
	<title>TranscribeAI — Ubah audio jadi teks</title>
	<meta
		name="description"
		content="TranscribeAI: transkripsi audio berbasis AI yang cepat, akurat, dan mudah diedit."
	/>
</svelte:head>

{@render children()}
