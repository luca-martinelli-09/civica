<script lang="ts">
	import { currentTabInView } from '#lib/tabs.svelte.js';
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';

	/**
	 * Le sezioni di una pagina lunga, in `?sezione=`; la prima è quella senza parametro.
	 * Restituisce in `current` la sezione aperta. Va nella `toolbar` di `PageHeader`, che ha il bordo.
	 */
	let {
		tabs,
		label,
		current = $bindable()
	}: {
		/** Con `count`, quante cose contiene accanto al nome (come nella scheda della persona). */
		tabs: { id: string; label: string; count?: number }[];
		label: string;
		current?: string;
	} = $props();

	$effect.pre(() => {
		const asked = page.url.searchParams.get('sezione');
		current = tabs.find((t) => t.id === asked)?.id ?? tabs[0]?.id;
	});
	const href = (id: string) => {
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- copia usa e getta per costruire il link
		const q = new URLSearchParams(page.url.search);
		if (id === tabs[0]?.id) q.delete('sezione');
		else q.set('sezione', id);
		const s = q.toString();
		return `${page.url.pathname}${s ? `?${s}` : ''}`;
	};
</script>

<nav
	aria-label={label}
	class="tabs-scroll flex flex-wrap items-center gap-1"
	{@attach currentTabInView}
>
	{#each tabs as t (t.id)}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- la pagina corrente, con un'altra sezione -->
		<Button
			size="sm"
			variant={current === t.id ? 'secondary' : 'ghost'}
			href={href(t.id)}
			aria-current={current === t.id ? 'page' : undefined}
			data-sveltekit-reset={false}
			data-sveltekit-replacestate
		>
			{t.label}
			{#if t.count}<span class="text-xs text-muted-foreground tabular-nums">{t.count}</span>{/if}
		</Button>
	{/each}
</nav>
