<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { Button } from '#lib/components/ui/button/index.js';
	import { sections, visibleTabs } from '#lib/modules.js';
	import { m } from '#lib/paraglide/messages.js';
	import { currentTabInView } from '#lib/tabs.svelte.js';

	/**
	 * Le pagine di una voce del menu come schede: solo quelle dei moduli accesi, le avanzate in fondo.
	 * Le disegna `PageHeader`, nella sua testata sticky.
	 */
	const hidden = $derived<string[]>(page.data.me?.hidden_modules ?? []);
	const section = $derived(sections.find((s) => s.tabs.some((t) => t.route === page.route.id)));
	const tabs = $derived(section ? visibleTabs(section.tabs, hidden) : []);
</script>

{#snippet tab(route: string, label: string)}
	{@const current = page.route.id === route}
	<Button
		size="sm"
		variant={current ? 'secondary' : 'ghost'}
		href={resolve(route as '/(app)')}
		aria-current={current ? 'page' : undefined}
	>
		{label}
	</Button>
{/snippet}

{#if section && tabs.length > 1}
	<nav
		aria-label={section.label()}
		class="tabs-scroll flex flex-wrap items-center gap-1"
		{@attach currentTabInView}
	>
		{#each tabs.filter((t) => !t.advanced) as t (t.route)}
			{@render tab(t.route, t.label())}
		{/each}
		{#if tabs.some((t) => t.advanced)}
			<span class="ml-2 px-2 text-xs font-medium whitespace-nowrap text-muted-foreground"
				>{m.nav_advanced()}</span
			>
			{#each tabs.filter((t) => t.advanced) as t (t.route)}
				{@render tab(t.route, t.label())}
			{/each}
		{/if}
	</nav>
{/if}
