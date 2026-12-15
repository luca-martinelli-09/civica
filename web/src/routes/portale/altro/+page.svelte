<script lang="ts">
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import CircleUserRoundIcon from '@lucide/svelte/icons/circle-user-round';
	import IdCardIcon from '@lucide/svelte/icons/id-card';
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { items } from '../nav.js';
	import type { PageProps } from './$types';

	/** «Altro» della barra del telefono: le voci che non ci stanno, i miei dati e il profilo. */
	let { data }: PageProps = $props();

	const links = [
		...items.filter((i) => !i.bar).map((i) => ({ href: i.href, label: i.label, icon: i.icon })),
		{ href: resolve('/portale/dati'), label: m.portal_data_title, icon: IdCardIcon },
		{ href: resolve('/portale/profilo'), label: m.portal_nav_profile, icon: CircleUserRoundIcon }
	];
</script>

<svelte:head><title>{m.portal_nav_more()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_more()} />

<nav aria-label={m.portal_nav_more()}>
	<ul class="flex flex-col divide-y overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10">
		{#each links as l (l.href)}
			<li>
				<!-- eslint-disable svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() (nav.ts o chi chiama) -->
				<a
					href={l.href}
					class="flex min-h-14 items-center gap-3 px-5 py-3 outline-none hover:bg-muted/40 focus-visible:ring-[3px] focus-visible:ring-ring focus-visible:ring-inset"
				>
					<l.icon class="size-5 shrink-0 text-muted-foreground" aria-hidden="true" />
					<span class="flex-1 font-medium">{l.label()}</span>
					<ChevronRightIcon class="size-4 text-muted-foreground" aria-hidden="true" />
				</a>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
			</li>
		{/each}
	</ul>
</nav>
