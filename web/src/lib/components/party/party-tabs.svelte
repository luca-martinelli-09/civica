<script lang="ts" module>
	/** Una sezione della scheda, con quante cose contiene accanto al nome. */
	export type PartyTab = { id: string; label: string; count?: number };
</script>

<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { currentTabInView } from '#lib/tabs.svelte.js';

	/** Le sezioni della scheda di una persona o di un'organizzazione (`?sezione=`). */
	let { tabs, current, href }: { tabs: PartyTab[]; current: string; href: (id: string) => string } =
		$props();
</script>

<nav
	aria-label={m.person_tabs()}
	class="tabs-scroll flex flex-wrap items-center gap-1 border-b pb-2"
	{@attach currentTabInView}
>
	{#each tabs as t (t.id)}
		<Button
			size="sm"
			variant={current === t.id ? 'secondary' : 'ghost'}
			class={['shrink-0', current !== t.id && 'text-muted-foreground']}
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
