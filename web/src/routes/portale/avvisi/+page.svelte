<script lang="ts">
	import MegaphoneIcon from '@lucide/svelte/icons/megaphone';
	import { period } from '#lib/announcements.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RichText from '#lib/components/app/rich-text.svelte';
	import type { Schemas } from '#lib/api.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import FeaturedBand from '../featured-band.svelte';
	import type { PageProps } from './$types';

	/** Gli avvisi dell'associazione per la famiglia, anche quelli non ricevuti per email e
	 * quelli solo per l'area riservata, nel loro periodo; in cima quelli in primo piano. */
	let { data }: PageProps = $props();

	const featured = $derived(data.announcements.filter((a) => a.featured));
	const others = $derived(data.announcements.filter((a) => !a.featured));
</script>

<svelte:head><title>{m.nav_announcements()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.nav_announcements()} description={m.portal_an_description()} />

{#snippet content(a: Schemas['PortalAnnouncement'])}
	<RichText html={a.body} class="max-w-4xl" />
	<p class="text-xs text-muted-foreground">
		{[dateTime(a.created_at), a.audience_name, !a.send_email && period(a)]
			.filter(Boolean)
			.join(' · ')}
	</p>
{/snippet}

{#if data.announcements.length === 0}
	<EmptyState title={m.portal_an_none()} />
{/if}

{#if featured.length}
	<FeaturedBand>
		<ul class="flex flex-col gap-3">
			{#each featured as a (a.id)}
				<li
					class="flex items-start gap-3 rounded-xl bg-card px-5 py-4 ring-1 ring-foreground/10 sm:gap-4 md:px-6 md:py-5"
				>
					<span
						class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/8 text-primary sm:size-11"
					>
						<MegaphoneIcon class="size-5" aria-hidden="true" />
					</span>
					<div class="flex min-w-0 flex-1 flex-col gap-2">
						<h3 class="text-lg leading-snug font-semibold">{a.title}</h3>
						{@render content(a)}
					</div>
				</li>
			{/each}
		</ul>
	</FeaturedBand>
{/if}

{#if others.length}
	<ul class="flex flex-col divide-y overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10">
		{#each others as a (a.id)}
			<li class="flex flex-col gap-2 px-5 py-4 md:px-6">
				<h2 class="font-semibold">{a.title}</h2>
				{@render content(a)}
			</li>
		{/each}
	</ul>
{/if}
