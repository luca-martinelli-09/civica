<script lang="ts">
	import StarIcon from '@lucide/svelte/icons/star';
	import { period } from '#lib/announcements.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Gli avvisi dell'associazione per la famiglia, anche quelli non ricevuti per email e
	 * quelli solo per l'area riservata, nel loro periodo. */
	let { data }: PageProps = $props();
</script>

<svelte:head><title>{m.nav_announcements()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.nav_announcements()} description={m.portal_an_description()} />

{#if data.announcements.length === 0}
	<EmptyState title={m.portal_an_none()} />
{:else}
	<ul class="flex flex-col divide-y overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10">
		{#each data.announcements as a (a.id)}
			<li class="flex flex-col gap-2 px-5 py-4 md:px-6">
				<div class="flex flex-wrap items-center gap-x-3 gap-y-1">
					<h2 class="font-semibold">{a.title}</h2>
					{#if a.featured}
						<Chip><StarIcon aria-hidden="true" />{m.portal_featured()}</Chip>
					{/if}
				</div>
				<p class="max-w-prose text-sm whitespace-pre-line">{a.body}</p>
				<p class="text-xs text-muted-foreground">
					{[dateTime(a.created_at), a.audience_name, !a.send_email && period(a)]
						.filter(Boolean)
						.join(' · ')}
				</p>
			</li>
		{/each}
	</ul>
{/if}
