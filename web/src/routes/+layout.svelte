<script lang="ts">
	import './layout.css';
	import favicon from '#lib/assets/favicon.svg';
	import Toaster from '#lib/components/app/toaster.svelte';
	import { applySiteTheme, DEFAULT_THEME } from '#lib/site-theme.js';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();

	// la copia di `site` che il service worker tiene per chi è senza rete può essere di prima del tema
	const theme = $derived(data.site.theme ?? DEFAULT_THEME);
	const platform = $derived(!data.site.backoffice_host);
	const icon = $derived(`/api/site/icon?v=${theme.icon ?? theme.accent.slice(1)}`);
	$effect.pre(() => applySiteTheme(theme));
</script>

<svelte:head>
	{#if platform}
		<link rel="icon" href={favicon} />
		<link rel="manifest" href="/platform/manifest.webmanifest" />
		<link rel="apple-touch-icon" href="/platform/apple-touch-icon.png" />
	{:else}
		<!-- ogni ente è un'app a sé: nome, icona e colore vengono dalle sue impostazioni -->
		<link rel="icon" href={icon} />
		<link rel="manifest" href="/api/site/manifest" />
		<meta name="apple-mobile-web-app-title" content={data.site.name} />
		<!-- iOS vuole un PNG: senza icona caricata fa da sé -->
		{#if theme.icon}<link rel="apple-touch-icon" href={icon} />{/if}
	{/if}
</svelte:head>

{@render children()}
<Toaster />
